//! Real independent ChaCha20-Poly1305 / AES-128-GCM / AES-256-GCM record Seal/Open.
//! WBD compatibility is NOT TLS: 5B outer + 8B protected PN + cipher/tag.
//! Pinned source: wobuzhidao@a7a82db31fe736ffedee330795a3234d358f1984
//! internal/tlsrecord/record.go and suite.go, real six Go wire oracles.
//! Suite-specific authentic 8B HP; no replay window or product qualification.
#![deny(unsafe_code)]

use aws_lc_rs::aead::{self, Aad, LessSafeKey, Nonce, UnboundKey};
use chacha20::cipher::{Block, KeyIvInit, StreamCipher, StreamCipherSeek, StreamCipherCore, StreamCipherSeekCore};
use chacha20::{ChaCha20, ChaChaCore};
use chacha20::cipher::consts::U10;
use aes::{Aes128, Aes256};
use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};

#[cfg(any(test, feature = "m0-fec2-record-probe", feature = "fec2-product-record"))]
use crate::fec_v2::{AUTHENTICATED_FEC2_SOURCE_KIND,AUTHENTICATED_FEC2_REPAIR_KIND};

use crate::record_frame::{
    AEAD_TAG_LEN, AUTHENTICATED_HEALTH_KIND, AUTHENTICATED_LINK_KIND,
    FIXED_WIRE_OVERHEAD, MAX_WIRE_LEN, OUTER_HEADER_LEN, OUTER_TYPE,
    OUTER_VERSION, PLAIN_FIXED_LEN, PROTECTED_PN_LEN,
};

const CIPHER_OFFSET: usize = OUTER_HEADER_LEN + PROTECTED_PN_LEN;
const AAD_LEN: usize = OUTER_HEADER_LEN + PROTECTED_PN_LEN;
const HP_SAMPLE_LEN: usize = 16;
const INNER_MARKER: u8 = 0x17;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CryptoError {
    WireLimit,
    Capacity,
    InvalidLength,
    InvalidHeader,
    InvalidKind,
    InvalidInnerMarker,
    PnExhausted,
    Authentication,
    PrimitiveFailure,
    UnsupportedSuite,
}


/// Exact authenticated old-Go suite IDs. The caller binds a direction's
/// suite-separated keys during admission. This module does NOT negotiate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum RecordSuite {
    ChaCha20Poly1305 = 1,
    Aes128Gcm = 2,
    Aes256Gcm = 3,
}

impl TryFrom<u8> for RecordSuite {
    type Error = CryptoError;
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::ChaCha20Poly1305),
            2 => Ok(Self::Aes128Gcm),
            3 => Ok(Self::Aes256Gcm),
            _ => Err(CryptoError::UnsupportedSuite),
        }
    }
}

/// HP is independently keyed and its AES schedule is created exactly once
/// per lane. Neither QUIC's truncated 5B mask nor an AEAD key is used for HP.
enum HeaderProtection {
    ChaCha([u8; 32]),
    Aes128(Aes128),
    Aes256(Aes256),
}

impl HeaderProtection {
    fn new(suite: RecordSuite, hp_key: &[u8; 32]) -> Self {
        match suite {
            RecordSuite::ChaCha20Poly1305 => Self::ChaCha(*hp_key),
            RecordSuite::Aes128Gcm =>
                Self::Aes128(Aes128::new(GenericArray::from_slice(&hp_key[..16]))),
            RecordSuite::Aes256Gcm =>
                Self::Aes256(Aes256::new(GenericArray::from_slice(hp_key))),
        }
    }

    fn mask(&self, ciphertext_and_tag: &[u8]) -> Result<[u8; 8], CryptoError> {
        if ciphertext_and_tag.len() < HP_SAMPLE_LEN {
            return Err(CryptoError::InvalidLength);
        }
        match self {
            Self::ChaCha(key) => chacha_hp_mask(key, ciphertext_and_tag),
            Self::Aes128(cipher) => {
                let mut block = GenericArray::clone_from_slice(&ciphertext_and_tag[..HP_SAMPLE_LEN]);
                cipher.encrypt_block(&mut block);
                let mut mask = [0u8; 8];
                mask.copy_from_slice(&block[..8]);
                Ok(mask)
            }
            Self::Aes256(cipher) => {
                let mut block = GenericArray::clone_from_slice(&ciphertext_and_tag[..HP_SAMPLE_LEN]);
                cipher.encrypt_block(&mut block);
                let mut mask = [0u8; 8];
                mask.copy_from_slice(&block[..8]);
                Ok(mask)
            }
        }
    }
}

/// Raw 76B direction material from the authenticated Go V4 exporter.
/// Caller MUST supply direction+suite-separated material from the trusted
/// admission; do not derive V4 keys by aliasing old V3 exporter bytes.
pub struct DirectionKeys {
    pub aead_key: [u8; 32],
    pub iv: [u8; 12],
    pub hp_key: [u8; 32],
}

/// H3400 experimental XOR obfuscation mode (scheme B). NOT encryption, NOT
/// authentication and NOT integrity-checked: it only keeps the TLS-like record
/// shape while replacing AEAD+HP with a register-resident XOR keystream so weak
/// devices avoid ChaCha/AES/Poly1305 per packet.
/// Enabled only when process env `WBD_XOR_OBFS=1`; default AEAD path unchanged.
/// The per-direction 16B base key comes from this direction's 76B secret
/// material, so handshake, KDF and the 248B Go->Rust cold bundle stay untouched.
/// Wire length and outer layout are identical to AEAD records (5B outer + 8B PN
/// slot + body + 16B trailer), so record_frame/MTU/FEC/replay code needs no
/// change. The body stream is position-dependent (base + word_index*INC) with a
/// per-packet base (key ^ pn*C), so zero padding/trailer encrypt to varying
/// bytes and no 4KB pad table is needed.
const OBFS_INC: u64 = 0x9E37_79B9_7F4A_7C15;
const OBFS_PN_MUL: u64 = 0xD1B5_4A32_D192_ED03;
const OBFS_SEED_DOMAIN: u64 = 0x584F_524F_4253_0002; // "XOROBS\0\2"

fn xor_obfs_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("WBD_XOR_OBFS").as_deref() == Some(std::ffi::OsStr::new("1"))
    })
}

#[inline]
fn splitmix64_next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

struct Obfs {
    key: u64,
    pn_mask: u64,
    scalar: bool,
}

impl Obfs {
    fn new(keys: &DirectionKeys) -> Self {
        let scalar = std::env::var_os("WBD_XOR_OBFS_SCALAR").as_deref()
            == Some(std::ffi::OsStr::new("1"));
        Self::new_with_scalar(keys, scalar)
    }

    fn new_with_scalar(keys: &DirectionKeys, scalar: bool) -> Self {
        let k0 = u64::from_le_bytes(keys.aead_key[0..8].try_into().unwrap());
        let k1 = u64::from_le_bytes(keys.aead_key[8..16].try_into().unwrap());
        let i0 = u64::from_le_bytes(keys.iv[0..8].try_into().unwrap());
        let h0 = u64::from_le_bytes(keys.hp_key[0..8].try_into().unwrap());
        let mut s = k0
            ^ k1.rotate_left(23)
            ^ i0.rotate_left(41)
            ^ h0.rotate_left(7)
            ^ OBFS_SEED_DOMAIN;
        let key = splitmix64_next(&mut s);
        let pn_mask = splitmix64_next(&mut s);
        Self { key, pn_mask, scalar }
    }

    #[inline]
    fn packet_key(&self, pn: u64) -> u64 {
        self.key ^ pn.wrapping_mul(OBFS_PN_MUL) ^ pn.rotate_left(31)
    }

    #[inline]
    #[allow(unsafe_code)]
    fn xor_in_place(&self, pn: u64, buf: &mut [u8]) {
        let base = self.packet_key(pn);
        if self.scalar {
            // Naive reference: word j (8B LE) XOR (base + j*OBFS_INC).
            for (i, byte) in buf.iter_mut().enumerate() {
                let w = base.wrapping_add((i as u64 / 8).wrapping_mul(OBFS_INC));
                *byte ^= (w >> ((i % 8) * 8)) as u8;
            }
            return;
        }
        #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
        {
            // SAFETY: SSE2 is baseline on x86_64 and NEON is baseline on
            // aarch64; both implementations use only in-bounds slice accesses.
            unsafe { xor_obfs_apply(base, buf) };
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        xor_obfs_apply(base, buf);
    }
}

/// Hardware-accelerated XOR keystream (scheme B). Block i (16B) XORs word 2i
/// with `k` and word 2i+1 with `k + OBFS_INC`; `k` advances by 2*OBFS_INC per
/// block. Explicit SSE2/NEON intrinsics guarantee vector instructions on the
/// baseline targets; the CI workflow inspects the emitted assembly.
#[inline]
fn xor_obfs_tail(mut k: u64, rem: &mut [u8]) {
    let m = k.to_le_bytes();
    let n0 = rem.len().min(8);
    for i in 0..n0 {
        rem[i] ^= m[i];
    }
    if rem.len() > 8 {
        k = k.wrapping_add(OBFS_INC);
        let m = k.to_le_bytes();
        for i in 8..rem.len() {
            rem[i] ^= m[i - 8];
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[inline(never)]
#[target_feature(enable = "sse2")]
#[allow(unsafe_code)]
unsafe fn xor_obfs_apply(base: u64, buf: &mut [u8]) {
    use core::arch::x86_64::*;
    let end16 = buf.len() & !15;
    let (head, tail) = buf.split_at_mut(end16);
    let mut key = _mm_set_epi64x(
        base.wrapping_add(OBFS_INC) as i64,
        base as i64,
    );
    let step = _mm_set1_epi64x(OBFS_INC.wrapping_mul(2) as i64);
    let mut offset = 0usize;
    while offset < end16 {
        let p = head.as_mut_ptr().add(offset) as *mut __m128i;
        let v = _mm_loadu_si128(p);
        _mm_storeu_si128(p, _mm_xor_si128(v, key));
        key = _mm_add_epi64(key, step);
        offset += 16;
    }
    xor_obfs_tail(
        base.wrapping_add((end16 as u64 / 8).wrapping_mul(OBFS_INC)),
        tail,
    );
}

#[cfg(target_arch = "aarch64")]
#[inline(never)]
#[target_feature(enable = "neon")]
#[allow(unsafe_code)]
unsafe fn xor_obfs_apply(base: u64, buf: &mut [u8]) {
    use core::arch::aarch64::*;
    let end16 = buf.len() & !15;
    let (head, tail) = buf.split_at_mut(end16);
    let mut init = [base, base.wrapping_add(OBFS_INC)];
    let mut key = vld1q_u64(init.as_mut_ptr());
    let step = vdupq_n_u64(OBFS_INC.wrapping_mul(2));
    let mut offset = 0usize;
    while offset < end16 {
        let p = head.as_mut_ptr().add(offset) as *mut u64;
        let v = vld1q_u64(p);
        vst1q_u64(p, veorq_u64(v, key));
        key = vaddq_u64(key, step);
        offset += 16;
    }
    xor_obfs_tail(
        base.wrapping_add((end16 as u64 / 8).wrapping_mul(OBFS_INC)),
        tail,
    );
}

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
#[inline(never)]
fn xor_obfs_apply(base: u64, buf: &mut [u8]) {
    for (i, byte) in buf.iter_mut().enumerate() {
        let w = base.wrapping_add((i as u64 / 8).wrapping_mul(OBFS_INC));
        *byte ^= (w >> ((i % 8) * 8)) as u8;
    }
}

/// A lane-local TX key and non-wrapping, never-rolled-back PN allocator.
/// Calling seal burns a PN even when capacity or validation later fails.
pub struct LaneTxCrypto {
    aead: LessSafeKey,
    iv: [u8; 12],
    hp: HeaderProtection,
    max_wire: usize,
    next_pn: u64,
    exhausted: bool,
    obfs: Option<Obfs>,
}

/// Lane-local authenticated record opener. Replay/epoch detection belongs
/// to the authenticated RX owner; this type does not falsely deduplicate.
pub struct LaneRxCrypto {
    aead: LessSafeKey,
    iv: [u8; 12],
    hp: HeaderProtection,
    max_wire: usize,
    obfs: Option<Obfs>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct OpenedRecord<'a> {
    pub pn: u64,
    pub kind: u8,
    /// Borrowed from the single authenticated caller-owned record buffer;
    /// excludes the encrypted kind, trailer marker, zeros and AEAD tag.
    pub payload: &'a [u8],
}

fn new_aead(suite: RecordSuite, keys: &[u8; 32]) -> Result<LessSafeKey, CryptoError> {
    let unbound = match suite {
        RecordSuite::ChaCha20Poly1305 =>
            UnboundKey::new(&aead::CHACHA20_POLY1305, keys),
        RecordSuite::Aes128Gcm =>
            UnboundKey::new(&aead::AES_128_GCM, &keys[..16]),
        RecordSuite::Aes256Gcm =>
            UnboundKey::new(&aead::AES_256_GCM, keys),
    }.map_err(|_| CryptoError::PrimitiveFailure)?;
    Ok(LessSafeKey::new(unbound))
}
fn validated_limit(limit: usize) -> Result<usize, CryptoError> {
    if !(FIXED_WIRE_OVERHEAD..=MAX_WIRE_LEN).contains(&limit) {
        return Err(CryptoError::WireLimit);
    }
    Ok(limit)
}
fn record_nonce(iv: &[u8; 12], pn: u64) -> Nonce {
    let mut bytes = *iv;
    for (nonce_byte, pn_byte) in bytes[4..].iter_mut().zip(pn.to_be_bytes()) {
        *nonce_byte ^= pn_byte;
    }
    Nonce::assume_unique_for_key(bytes)
}

/// WBD uses 8 *full* header-protection bytes, NOT a 5B QUIC HP function.
/// First 4 sample bytes form the little-endian ChaCha block counter;
/// next 12 bytes are nonce. Sample may partly overlap the authentication tag.
fn chacha_hp_mask(hp_key: &[u8; 32], ciphertext_and_tag: &[u8]) -> Result<[u8; 8], CryptoError> {
    if ciphertext_and_tag.len() < HP_SAMPLE_LEN { return Err(CryptoError::InvalidLength); }
    let sample = &ciphertext_and_tag[..HP_SAMPLE_LEN];
    let counter = u32::from_le_bytes(sample[..4].try_into().map_err(|_|CryptoError::InvalidLength)?);
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&sample[4..16]);
    // HP needs exactly 8 bytes from ONE independent block, including the
    // last legal u32 counter. The 0.9.1 streaming wrapper rejects that last
    // block to prevent continuing after wrap. Generate that block only and
    // discard its core immediately; never reuse a wrapped stream state.
    #[cfg(target_os="linux")]
    {
        static DIRECT:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
        if *DIRECT.get_or_init(||std::env::var_os("WBD_H3185_HP_CORE").as_deref()==Some(std::ffi::OsStr::new("1"))) {
            return Ok(chacha_hp_one_block(hp_key,&nonce,counter));
        }
    }
    if counter == u32::MAX {
        return Ok(chacha_hp_one_block(hp_key,&nonce,counter));
    }
    Ok(chacha_hp_stream(hp_key,&nonce,counter))
}

// The existing terminal-counter implementation is also valid for every
// ordinary counter. It invokes the identical ChaCha20 core once, without
// maintaining or seeking an independent streaming wrapper.
#[inline]
fn chacha_hp_one_block(hp_key:&[u8;32],nonce:&[u8;12],counter:u32)->[u8;8]{
    let mut core=ChaChaCore::<U10>::new(hp_key.into(),nonce.into());
    core.set_block_pos(counter);
    let mut block=Block::<ChaChaCore<U10>>::default();
    core.write_keystream_block(&mut block);
    let mut mask=[0u8;8];
    mask.copy_from_slice(&block[..8]);
    mask
}
#[inline]
fn chacha_hp_stream(hp_key:&[u8;32],nonce:&[u8;12],counter:u32)->[u8;8]{
    let mut cipher=ChaCha20::new(hp_key.into(),nonce.into());
    cipher.seek(u64::from(counter)*64);
    let mut mask=[0u8;8];
    cipher.apply_keystream(&mut mask);
    mask
}

impl LaneTxCrypto {
    /// Read-only next PN for an active scoped owner's low-rate START
    /// preannouncement. Does not allocate a PN or authorize delivery.
    pub fn next_packet_number(&self)->Option<u64>{
        (!self.exhausted).then_some(self.next_pn)
    }
    pub fn new(keys: DirectionKeys, max_wire: usize) -> Result<Self, CryptoError> {
        Self::new_for_suite(keys, max_wire, RecordSuite::ChaCha20Poly1305)
    }

    pub fn new_for_suite(
        keys: DirectionKeys, max_wire: usize, suite: RecordSuite,
    ) -> Result<Self, CryptoError> {
        let obfs = xor_obfs_enabled().then_some(false);
        Self::new_for_suite_mode(keys, max_wire, suite, obfs)
    }

    fn new_for_suite_mode(
        keys: DirectionKeys, max_wire: usize, suite: RecordSuite, obfs: Option<bool>,
    ) -> Result<Self, CryptoError> {
        let max_wire = validated_limit(max_wire)?;
        let obfs = obfs.map(|scalar| Obfs::new_with_scalar(&keys, scalar));
        Ok(Self { aead:new_aead(suite, &keys.aead_key)?, iv:keys.iv,
            hp:HeaderProtection::new(suite,&keys.hp_key),
            max_wire, next_pn:0, exhausted:false, obfs })
    }

    /// Input: OWNED unique wire buffer whose business bytes already occupy
    /// [14 .. 14+payload_len]. This method never copies the business packet
    /// into another Vec and never allocates a second record buffer.
    ///
    /// On success, returns (reserved_pn, exact_full_wire_len). A failure burns
    /// that PN and MUST NOT be published as a FrozenRecord.
    pub fn seal_in_place(
        &mut self, kind: u8, wire: &mut [u8], payload_len: usize, padding: usize,
    ) -> Result<(u64, usize), CryptoError> {
        self.seal_allowed_in_place(kind,wire,payload_len,padding,false)
    }

    /// Private opt-in only. The caller must FIRST prove protected Go V4
    /// capability, KDF, generation/epoch/direction and exact applied policy.
    /// This does not grant that authority: the original normal entry above
    /// always rejects kinds 2/3, and default production omits this API.
    /// Sharing self preserves one genuine PN allocator across old and V2
    /// record kinds. No second AEAD context or packet numbering path.
    #[cfg(any(test, feature = "m0-fec2-record-probe", feature = "fec2-product-record"))]
    pub fn seal_fec2_after_admission_in_place(
        &mut self, kind: u8, wire: &mut [u8], payload_len: usize, padding: usize,
    ) -> Result<(u64,usize),CryptoError> {
        self.seal_allowed_in_place(kind,wire,payload_len,padding,true)
    }

    fn seal_allowed_in_place(
        &mut self, kind:u8, wire:&mut [u8], payload_len:usize,padding:usize,
        allow_fec2:bool,
    ) -> Result<(u64,usize),CryptoError> {
        if self.exhausted { return Err(CryptoError::PnExhausted); }
        let pn = self.next_pn;
        if pn == u64::MAX { self.exhausted = true; } else { self.next_pn += 1; }

        if !(if allow_fec2 {matches!(kind,2|3)}
             else {matches!(kind,AUTHENTICATED_LINK_KIND|AUTHENTICATED_HEALTH_KIND)}) {
            return Err(CryptoError::InvalidKind);
        }
        let used = FIXED_WIRE_OVERHEAD
            .checked_add(payload_len)
            .and_then(|v|v.checked_add(padding))
            .ok_or(CryptoError::InvalidLength)?;
        if used > self.max_wire { return Err(CryptoError::InvalidLength); }
        if wire.len() < used { return Err(CryptoError::Capacity); }

        let body_len = used - OUTER_HEADER_LEN;
        let header = crate::record_frame::outer_header_for_body(body_len,self.max_wire)
            .map_err(|_|CryptoError::InvalidLength)?;
        wire[..OUTER_HEADER_LEN].copy_from_slice(&header);
        let plain_end = used - AEAD_TAG_LEN;
        if let Some(obfs) = self.obfs.as_ref() {
            wire[OUTER_HEADER_LEN..CIPHER_OFFSET]
                .copy_from_slice(&(pn ^ obfs.pn_mask).to_be_bytes());
            let plain = &mut wire[CIPHER_OFFSET..plain_end];
            plain[0] = kind;
            plain[1+payload_len] = INNER_MARKER;
            plain[2+payload_len..].fill(0);
            // No checksum and no integrity check (scheme B): the 16B trailer
            // stays zero in plaintext and becomes keystream bytes after XOR,
            // so the wire keeps the exact AEAD record length/shape.
            wire[plain_end..used].fill(0);
            obfs.xor_in_place(pn, &mut wire[CIPHER_OFFSET..used]);
            return Ok((pn, used));
        }
        wire[OUTER_HEADER_LEN..CIPHER_OFFSET].copy_from_slice(&pn.to_be_bytes());
        let mut aad = [0u8; AAD_LEN];
        aad.copy_from_slice(&wire[..AAD_LEN]);

        let plain = &mut wire[CIPHER_OFFSET..plain_end];
        plain[0] = kind;
        plain[1+payload_len] = INNER_MARKER;
        plain[2+payload_len..].fill(0);
        let tag = match self.aead.seal_in_place_separate_tag(
            record_nonce(&self.iv,pn),Aad::from(aad),plain)
        {
            Ok(tag) => tag,
            Err(_) => {
                wire[..used].fill(0);
                return Err(CryptoError::PrimitiveFailure);
            }
        };
        wire[plain_end..used].copy_from_slice(tag.as_ref());
        let mask = self.hp.mask(&wire[CIPHER_OFFSET..used])?;
        for (byte,m) in wire[OUTER_HEADER_LEN..CIPHER_OFFSET].iter_mut().zip(mask) {
            *byte ^= m;
        }
        Ok((pn,used))
    }

    #[cfg(test)]
    pub(crate) fn from_test_pn(keys: DirectionKeys, max_wire: usize, pn: u64) -> Self {
        Self::from_test_pn_for_suite(keys, max_wire, pn, RecordSuite::ChaCha20Poly1305)
    }

    #[cfg(test)]
    pub(crate) fn from_test_pn_for_suite(
        keys: DirectionKeys, max_wire: usize, pn: u64, suite: RecordSuite,
    ) -> Self {
        let mut tx = Self::new_for_suite(keys,max_wire,suite).unwrap();
        tx.next_pn = pn;
        tx
    }

    #[cfg(test)]
    pub(crate) fn from_test_pn_for_suite_obfs(
        keys: DirectionKeys, max_wire: usize, pn: u64, suite: RecordSuite, scalar: bool,
    ) -> Self {
        let mut tx = Self::new_for_suite_mode(keys, max_wire, suite, Some(scalar)).unwrap();
        tx.next_pn = pn;
        tx
    }
}

impl LaneRxCrypto {
    pub fn new(keys: DirectionKeys, max_wire: usize) -> Result<Self, CryptoError> {
        Self::new_for_suite(keys, max_wire, RecordSuite::ChaCha20Poly1305)
    }

    pub fn new_for_suite(
        keys: DirectionKeys, max_wire: usize, suite: RecordSuite,
    ) -> Result<Self, CryptoError> {
        let obfs = xor_obfs_enabled().then_some(false);
        Self::new_for_suite_mode(keys, max_wire, suite, obfs)
    }

    fn new_for_suite_mode(
        keys: DirectionKeys, max_wire: usize, suite: RecordSuite, obfs: Option<bool>,
    ) -> Result<Self, CryptoError> {
        let max_wire = validated_limit(max_wire)?;
        let obfs = obfs.map(|scalar| Obfs::new_with_scalar(&keys, scalar));
        Ok(Self { aead:new_aead(suite, &keys.aead_key)?, iv:keys.iv,
            hp:HeaderProtection::new(suite,&keys.hp_key), max_wire, obfs })
    }

    #[cfg(test)]
    pub(crate) fn new_for_suite_obfs(
        keys: DirectionKeys, max_wire: usize, suite: RecordSuite, scalar: bool,
    ) -> Result<Self, CryptoError> {
        Self::new_for_suite_mode(keys, max_wire, suite, Some(scalar))
    }

    /// Opens EXACTLY one record in place, only returns bytes after real AEAD
    /// success. Authentication failure taints wire memory; caller must discard.
    /// Framing length mismatch is terminal for the stream (no magic resync).
    pub fn open_in_place<'a>(&self, wire: &'a mut [u8]) -> Result<OpenedRecord<'a>, CryptoError> {
        self.open_allowed_in_place(wire,false)
    }

    /// Opt-in ONLY after the independently protected Go V4 feature bit/KDF
    /// has been bound to this lane. Returns the same authenticated borrow;
    /// PN replay admission and inner FEC scope parsing remain caller duties.
    /// Old opener remains default and rejects even VALID encrypted kind2/3.
    #[cfg(any(test,feature = "m0-fec2-record-probe", feature = "fec2-product-record"))]
    pub fn open_with_fec2_after_admission_in_place<'a>(
        &self, wire:&'a mut [u8],
    )->Result<OpenedRecord<'a>,CryptoError>{
        self.open_allowed_in_place(wire,true)
    }

    fn open_allowed_in_place<'a>(
        &self, wire:&'a mut [u8], allow_fec2:bool,
    )->Result<OpenedRecord<'a>, CryptoError>{
        if wire.len() < FIXED_WIRE_OVERHEAD || wire.len() > self.max_wire {
            return Err(CryptoError::InvalidLength);
        }
        if wire[0] != OUTER_TYPE || wire[1..3] != OUTER_VERSION {
            return Err(CryptoError::InvalidHeader);
        }
        let declared = u16::from_be_bytes([wire[3],wire[4]]) as usize;
        if declared + OUTER_HEADER_LEN != wire.len() {
            return Err(CryptoError::InvalidLength);
        }
        if let Some(obfs) = self.obfs.as_ref() {
            let pn_bytes: [u8; PROTECTED_PN_LEN] =
                wire[OUTER_HEADER_LEN..CIPHER_OFFSET].try_into().unwrap();
            let pn = u64::from_be_bytes(pn_bytes) ^ obfs.pn_mask;
            obfs.xor_in_place(pn, &mut wire[CIPHER_OFFSET..]);
            // Scheme B: no checksum, no trailer validation. The last 16B are
            // ignored keystream bytes; only structural marker/kind checks run.
            let plain_end = wire.len() - AEAD_TAG_LEN;
            let plain = &wire[CIPHER_OFFSET..plain_end];
            if plain.len() < PLAIN_FIXED_LEN { return Err(CryptoError::InvalidLength); }
            let mut marker_at = plain.len() - 1;
            while marker_at >= 1 && plain[marker_at] == 0 { marker_at -= 1; }
            if marker_at < 1 || plain[marker_at] != INNER_MARKER {
                return Err(CryptoError::InvalidInnerMarker);
            }
            let kind = plain[0];
            if kind != AUTHENTICATED_LINK_KIND && kind != AUTHENTICATED_HEALTH_KIND
                && !(allow_fec2 && matches!(kind, 2 | 3)) {
                return Err(CryptoError::InvalidKind);
            }
            return Ok(OpenedRecord { pn, kind, payload: &plain[1..marker_at] });
        }
        let mask = self.hp.mask(&wire[CIPHER_OFFSET..])?;
        let mut pn_bytes = [0u8; PROTECTED_PN_LEN];
        pn_bytes.copy_from_slice(&wire[OUTER_HEADER_LEN..CIPHER_OFFSET]);
        for (byte,m) in pn_bytes.iter_mut().zip(mask) { *byte ^= m; }
        let pn = u64::from_be_bytes(pn_bytes);
        let mut aad = [0u8; AAD_LEN];
        aad[..OUTER_HEADER_LEN].copy_from_slice(&wire[..OUTER_HEADER_LEN]);
        aad[OUTER_HEADER_LEN..].copy_from_slice(&pn_bytes);
        let plain = self.aead.open_in_place(
            record_nonce(&self.iv,pn),Aad::from(aad),&mut wire[CIPHER_OFFSET..]
        ).map_err(|_|CryptoError::Authentication)?;
        if plain.len() < PLAIN_FIXED_LEN { return Err(CryptoError::InvalidLength); }
        let mut marker_at = plain.len()-1;
        while marker_at>=1 && plain[marker_at]==0 {marker_at-=1;}
        if marker_at < 1 || plain[marker_at] != INNER_MARKER {
            return Err(CryptoError::InvalidInnerMarker);
        }
        let kind=plain[0];
        if kind != AUTHENTICATED_LINK_KIND && kind != AUTHENTICATED_HEALTH_KIND
            && !(allow_fec2 && matches!(kind,2|3)) {
            return Err(CryptoError::InvalidKind);
        }
        Ok(OpenedRecord { pn, kind, payload:&plain[1..marker_at] })
    }
}

#[cfg(test)]
mod h2437_hp_counter_boundary {
    use super::*;
    #[test]
    fn h3185_one_block_exact_against_stream_and_full_wire() {
        let mut rng=0xf452_ab08_51d0_34cd_u64;
        let mut next=||{rng^=rng<<13;rng^=rng>>7;rng^=rng<<17;rng};
        for i in 0..8192 {
            let key:[u8;32]=std::array::from_fn(|_|next() as u8);
            let nonce:[u8;12]=std::array::from_fn(|_|next() as u8);
            let counter=match i{0=>0,1=>1,2=>u32::MAX-1,_=>(next() as u32).min(u32::MAX-1)};
            assert_eq!(chacha_hp_one_block(&key,&nonce,counter),chacha_hp_stream(&key,&nonce,counter));
        }
        // Actual lane seal+open uses the selected HP path, never a second
        // PN allocator or wire mode. Include tiny nonce sample/tag overlap,
        // odd/even payloads and padding.
        let key=[7u8;32];let hp=[9u8;32];let iv=[3u8;12];
        let keys=||DirectionKeys{aead_key:key,iv,hp_key:hp};
        let mut tx=LaneTxCrypto::new(keys(),2048).unwrap();
        let rx=LaneRxCrypto::new(keys(),2048).unwrap();
        for (i,n) in [0,1,2,3,15,16,17,63,64,65,127,128,511,512,1199,1200,1399,1400].into_iter().enumerate(){
            let mut wire=vec![0xa5;2048];
            let bytes:Vec<u8>=(0..n).map(|_|next() as u8).collect();
            wire[14..14+n].copy_from_slice(&bytes);
            let (pn,used)=tx.seal_in_place(AUTHENTICATED_LINK_KIND,&mut wire,n,i%17).unwrap();
            assert_eq!(pn,i as u64);
            let got=rx.open_in_place(&mut wire[..used]).unwrap();
            assert_eq!(got.pn,pn);assert_eq!(got.kind,AUTHENTICATED_LINK_KIND);assert_eq!(got.payload,&bytes[..]);
        }
    }
    #[test]
    #[ignore = "release microbenchmark; run explicitly on a quiet native CPU"]
    fn h3185_hp_core_microbenchmark(){
        use std::{hint::black_box,time::Instant};
        let hp:[u8;32]=std::array::from_fn(|i|(i*7) as u8);
        let nonce:[u8;12]=std::array::from_fn(|i|(i*11) as u8);
        let iters=200_000usize;
        for round in 0..4 {
            for direct in if round%2==0{[false,true]}else{[true,false]} {
                let start=Instant::now();let mut witness=0u64;
                for i in 0..iters {
                    let counter=(i as u32).wrapping_mul(65537).min(u32::MAX-1);
                    let out=if direct {
                        chacha_hp_one_block(black_box(&hp),black_box(&nonce),black_box(counter))
                    }else{
                        chacha_hp_stream(black_box(&hp),black_box(&nonce),black_box(counter))
                    };
                    witness^=u64::from_le_bytes(black_box(out));
                }
                eprintln!("H3185_HP_MICRO round={} direct={} calls={} ns={} witness={}",round,direct,iters,start.elapsed().as_nanos(),witness);
                black_box(witness);
            }
        }
    }
    #[test]
    fn terminal_block_regression_and_independent_vectors() {
        let key: [u8;32]=std::array::from_fn(|i|i as u8);
        let nonce:[u8;12]=std::array::from_fn(|i|i as u8);
        // Reproduce old primitive rejection; old infallible call panics.
        let mut old=ChaCha20::new((&key).into(), (&nonce).into());
        old.seek(u64::from(u32::MAX)*64);
        assert!(old.try_apply_keystream(&mut [0u8;8]).is_err());
        for (counter,expected) in [(0u32,[0x10,0x3a,0xf1,0x11,0xc1,0x8b,0x54,0x9d]),(1,[0x89,0xfb,0x08,0x00,0x29,0x17,0xa5,0x40]),(u32::MAX-1,[0x76,0xe8,0x8a,0x6c,0x6c,0x8e,0x86,0xc7]),(u32::MAX,[0x14,0xee,0xd1,0x49,0xcd,0x60,0xa4,0x56])] {
            let mut sample=[0u8;16];sample[..4].copy_from_slice(&counter.to_le_bytes());sample[4..].copy_from_slice(&nonce);
            assert_eq!(chacha_hp_mask(&key,&sample).unwrap(),expected,"counter {counter:#x}");
        }
    }
}

#[cfg(test)]
mod h3400_xor_obfs {
    use super::*;

    fn test_keys(tag: u8) -> DirectionKeys {
        let mut aead_key = [0u8; 32];
        let mut iv = [0u8; 12];
        let mut hp_key = [0u8; 32];
        for (i, b) in aead_key.iter_mut().enumerate() {
            *b = tag.wrapping_mul(31).wrapping_add((i as u8).wrapping_mul(7)).wrapping_add(1);
        }
        for (i, b) in iv.iter_mut().enumerate() {
            *b = tag.wrapping_mul(17).wrapping_add((i as u8).wrapping_mul(13)).wrapping_add(3);
        }
        for (i, b) in hp_key.iter_mut().enumerate() {
            *b = tag.wrapping_mul(29).wrapping_add((i as u8).wrapping_mul(11)).wrapping_add(5);
        }
        DirectionKeys { aead_key, iv, hp_key }
    }

    #[test]
    fn h3400_xor_obfs_roundtrip_boundaries_and_tls_like_wire() {
        let rx = LaneRxCrypto::new_for_suite_obfs(
            test_keys(0x11), MAX_WIRE_LEN, RecordSuite::ChaCha20Poly1305, false,
        ).unwrap();
        let mut tx = LaneTxCrypto::from_test_pn_for_suite_obfs(
            test_keys(0x11), MAX_WIRE_LEN, 0, RecordSuite::ChaCha20Poly1305, false,
        );
        for (i, n) in [0usize, 1, 15, 16, 17, 31, 63, 64, 511, 512, 1200, 1399, 1400,
                       4095, 4096, 4097, MAX_WIRE_LEN - 31].into_iter().enumerate() {
            let payload: Vec<u8> = (0..n).map(|k| ((k * 37 + i * 11 + 3) & 0xff) as u8).collect();
            let padding = if FIXED_WIRE_OVERHEAD + n + (i % 17) > MAX_WIRE_LEN { 0 } else { i % 17 };
            let kind = if i % 2 == 0 { AUTHENTICATED_LINK_KIND } else { AUTHENTICATED_HEALTH_KIND };
            let mut wire = vec![0u8; FIXED_WIRE_OVERHEAD + n + padding];
            wire[14..14 + n].copy_from_slice(&payload);
            let (pn, used) = tx.seal_in_place(kind, &mut wire, n, padding).unwrap();
            assert_eq!(pn, i as u64);
            assert_eq!(used, wire.len());
            let body = (used - OUTER_HEADER_LEN) as u16;
            assert_eq!(&wire[..5], &[OUTER_TYPE, OUTER_VERSION[0], OUTER_VERSION[1], (body >> 8) as u8, body as u8]);
            assert!(wire[used - 16..used].iter().any(|b| *b != 0), "trailer must not be plaintext zeros");
            let mut opened_wire = wire.clone();
            let rec = rx.open_in_place(&mut opened_wire).unwrap();
            assert_eq!(rec.pn, pn);
            assert_eq!(rec.kind, kind);
            assert_eq!(rec.payload, &payload[..]);
        }
    }

    #[test]
    fn h3400_xor_obfs_scalar_and_vector_paths_are_byte_identical() {
        let keys = test_keys(0x22);
        let obfs_v = Obfs::new_with_scalar(&keys, false);
        let obfs_s = Obfs::new_with_scalar(&keys, true);
        let mut rng = 0x1234_5678_9abc_def0u64;
        let mut next = || { rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17; rng };
        for len in [0usize, 1, 7, 8, 9, 31, 32, 4095, 4096, 4097, 8192, 12000, 16640] {
            let src: Vec<u8> = (0..len).map(|_| next() as u8).collect();
            let pn = next();
            let mut a = src.clone();
            let mut b = src.clone();
            obfs_v.xor_in_place(pn, &mut a);
            obfs_s.xor_in_place(pn, &mut b);
            assert_eq!(a, b, "len {len}");
            let base = obfs_v.packet_key(pn);
            let mut c = src.clone();
            for (i, byte) in c.iter_mut().enumerate() {
                let w = base.wrapping_add((i as u64 / 8).wrapping_mul(OBFS_INC));
                *byte ^= (w >> ((i % 8) * 8)) as u8;
            }
            assert_eq!(a, c, "naive len {len}");
            obfs_v.xor_in_place(pn, &mut a);
            assert_eq!(a, src);
        }
    }

    #[test]
    fn h3400_xor_obfs_scheme_b_has_no_integrity_check() {
        let mut tx = LaneTxCrypto::from_test_pn_for_suite_obfs(
            test_keys(0x33), 2048, 0, RecordSuite::ChaCha20Poly1305, false,
        );
        let payload: Vec<u8> = (0..700).map(|i| ((i * 13 + 5) & 0xff) as u8).collect();
        let mut wire = vec![0u8; FIXED_WIRE_OVERHEAD + 700];
        wire[14..714].copy_from_slice(&payload);
        let (_, used) = tx.seal_in_place(AUTHENTICATED_LINK_KIND, &mut wire, 700, 0).unwrap();
        let rx = LaneRxCrypto::new_for_suite_obfs(
            test_keys(0x33), 2048, RecordSuite::ChaCha20Poly1305, false,
        ).unwrap();
        let mut good = wire.clone();
        assert_eq!(rx.open_in_place(&mut good).unwrap().payload, &payload[..]);
        // Scheme B intentionally has no checksum/authentication: flipping a
        // payload bit is silently accepted and surfaces as a changed payload.
        let mut tampered = wire.clone();
        tampered[14 + 10] ^= 0x01;
        let rec = rx.open_in_place(&mut tampered).unwrap();
        assert_eq!(rec.payload.len(), payload.len());
        assert_eq!(rec.payload[10], payload[10] ^ 0x01);
        // Outer TLS-like header is still structurally validated.
        let mut bad = wire.clone();
        bad[0] = 0x16;
        assert_eq!(rx.open_in_place(&mut bad), Err(CryptoError::InvalidHeader));
        let mut bad = wire.clone();
        bad[3] ^= 0x01;
        assert_eq!(rx.open_in_place(&mut bad), Err(CryptoError::InvalidLength));
        // A different direction/lane key produces a different keystream.
        let wrong = LaneRxCrypto::new_for_suite_obfs(
            test_keys(0x34), 2048, RecordSuite::ChaCha20Poly1305, false,
        ).unwrap();
        let mut other = wire.clone();
        assert_ne!(wrong.open_in_place(&mut other).ok().map(|r| r.payload.to_vec()), Some(payload.clone()));
    }

    #[test]
    fn h3400_xor_obfs_direction_and_lane_key_separation() {
        let payload: Vec<u8> = (0..256).map(|i| i as u8).collect();
        let seal = |k: DirectionKeys| {
            let mut tx = LaneTxCrypto::from_test_pn_for_suite_obfs(
                k, 1024, 0, RecordSuite::ChaCha20Poly1305, false,
            );
            let mut w = vec![0u8; FIXED_WIRE_OVERHEAD + payload.len()];
            w[14..14 + payload.len()].copy_from_slice(&payload);
            tx.seal_in_place(AUTHENTICATED_LINK_KIND, &mut w, payload.len(), 0).unwrap();
            w
        };
        let c2s = seal(test_keys(0x41));
        let s2c = seal(test_keys(0x42));
        let lane2 = seal(test_keys(0x43));
        assert_ne!(&c2s[13..], &s2c[13..]);
        assert_ne!(&c2s[13..], &lane2[13..]);
    }

    #[test]
    fn h3400_xor_obfs_pn_exhaustion_and_fec2_kind_gate() {
        let mut tx = LaneTxCrypto::from_test_pn_for_suite_obfs(
            test_keys(0x55), MAX_WIRE_LEN, u64::MAX - 1, RecordSuite::ChaCha20Poly1305, false,
        );
        let rx = LaneRxCrypto::new_for_suite_obfs(
            test_keys(0x55), MAX_WIRE_LEN, RecordSuite::ChaCha20Poly1305, false,
        ).unwrap();
        for expect in [u64::MAX - 1, u64::MAX] {
            let mut w = [0u8; FIXED_WIRE_OVERHEAD];
            assert_eq!(tx.seal_in_place(AUTHENTICATED_LINK_KIND, &mut w, 0, 0).unwrap().0, expect);
            assert_eq!(rx.open_in_place(&mut w).unwrap().pn, expect);
        }
        assert_eq!(tx.seal_in_place(AUTHENTICATED_LINK_KIND, &mut [0u8; FIXED_WIRE_OVERHEAD], 0, 0), Err(CryptoError::PnExhausted));

        let mut tx2 = LaneTxCrypto::from_test_pn_for_suite_obfs(
            test_keys(0x56), MAX_WIRE_LEN, 0, RecordSuite::ChaCha20Poly1305, false,
        );
        let rx2 = LaneRxCrypto::new_for_suite_obfs(
            test_keys(0x56), MAX_WIRE_LEN, RecordSuite::ChaCha20Poly1305, false,
        ).unwrap();
        let mut w = vec![0u8; FIXED_WIRE_OVERHEAD + 4];
        w[14..18].copy_from_slice(b"fec2");
        let (_, used) = tx2.seal_fec2_after_admission_in_place(2, &mut w, 4, 0).unwrap();
        let mut old = w[..used].to_vec();
        assert_eq!(rx2.open_in_place(&mut old), Err(CryptoError::InvalidKind));
        let mut v2 = w[..used].to_vec();
        let rec = rx2.open_with_fec2_after_admission_in_place(&mut v2).unwrap();
        assert_eq!((rec.kind, rec.payload), (2, &b"fec2"[..]));
    }

    #[test]
    #[ignore = "release microbenchmark; run explicitly"]
    fn h3400_xor_obfs_microbenchmark() {
        use std::hint::black_box;
        use std::time::Instant;
        let sizes = [64usize, 512, 1400];
        for round in 0..3u32 {
            for &n in &sizes {
                let iters: usize = if n <= 64 { 120_000 } else if n <= 512 { 60_000 } else { 30_000 };
                let payload: Vec<u8> = (0..n).map(|i| ((i * 31 + 7) & 0xff) as u8).collect();
                let total = FIXED_WIRE_OVERHEAD + n;
                for (label, suite) in [("aead_chacha20_poly1305", RecordSuite::ChaCha20Poly1305),
                                       ("aead_aes128_gcm", RecordSuite::Aes128Gcm)] {
                    let mut tx = LaneTxCrypto::from_test_pn_for_suite(test_keys(0x5a), MAX_WIRE_LEN, 0, suite);
                    let mut buf = vec![0u8; total];
                    let t = Instant::now();
                    let mut sink = 0u64;
                    for _ in 0..iters {
                        buf[14..14 + n].copy_from_slice(&payload);
                        let (pn, used) = tx.seal_in_place(AUTHENTICATED_LINK_KIND, &mut buf, n, 0).unwrap();
                        sink ^= pn ^ used as u64;
                    }
                    black_box(sink);
                    eprintln!("H3400_BENCH round={} mode={} op=seal payload={} iters={} ns_per_packet={:.1}",
                        round, label, n, iters, t.elapsed().as_nanos() as f64 / iters as f64);
                }
                for (label, scalar) in [("xor_obfs_vec", false), ("xor_obfs_scalar", true)] {
                    let mut tx = LaneTxCrypto::from_test_pn_for_suite_obfs(
                        test_keys(0x5a), MAX_WIRE_LEN, 0, RecordSuite::ChaCha20Poly1305, scalar,
                    );
                    let mut buf = vec![0u8; total];
                    let t = Instant::now();
                    let mut sink = 0u64;
                    for _ in 0..iters {
                        buf[14..14 + n].copy_from_slice(&payload);
                        let (pn, used) = tx.seal_in_place(AUTHENTICATED_LINK_KIND, &mut buf, n, 0).unwrap();
                        sink ^= pn ^ used as u64;
                    }
                    black_box(sink);
                    eprintln!("H3400_BENCH round={} mode={} op=seal payload={} iters={} ns_per_packet={:.1}",
                        round, label, n, iters, t.elapsed().as_nanos() as f64 / iters as f64);
                }
                {
                    let mut tx = LaneTxCrypto::from_test_pn_for_suite(test_keys(0x5a), MAX_WIRE_LEN, 0, RecordSuite::ChaCha20Poly1305);
                    let mut wire = vec![0u8; total];
                    wire[14..14 + n].copy_from_slice(&payload);
                    let (_, used) = tx.seal_in_place(AUTHENTICATED_LINK_KIND, &mut wire, n, 0).unwrap();
                    let wire = &wire[..used];
                    let rx = LaneRxCrypto::new(test_keys(0x5a), MAX_WIRE_LEN).unwrap();
                    let mut scratch = vec![0u8; used];
                    let t = Instant::now();
                    let mut sink = 0u64;
                    for _ in 0..iters {
                        scratch.copy_from_slice(wire);
                        let rec = rx.open_in_place(&mut scratch).unwrap();
                        sink ^= rec.pn ^ rec.payload.len() as u64;
                    }
                    black_box(sink);
                    eprintln!("H3400_BENCH round={} mode=aead_chacha20_poly1305 op=open payload={} iters={} ns_per_packet={:.1}",
                        round, n, iters, t.elapsed().as_nanos() as f64 / iters as f64);
                }
                {
                    let mut tx = LaneTxCrypto::from_test_pn_for_suite_obfs(
                        test_keys(0x5a), MAX_WIRE_LEN, 0, RecordSuite::ChaCha20Poly1305, false,
                    );
                    let mut wire = vec![0u8; total];
                    wire[14..14 + n].copy_from_slice(&payload);
                    let (_, used) = tx.seal_in_place(AUTHENTICATED_LINK_KIND, &mut wire, n, 0).unwrap();
                    let wire = &wire[..used];
                    let rx = LaneRxCrypto::new_for_suite_obfs(
                        test_keys(0x5a), MAX_WIRE_LEN, RecordSuite::ChaCha20Poly1305, false,
                    ).unwrap();
                    let mut scratch = vec![0u8; used];
                    let t = Instant::now();
                    let mut sink = 0u64;
                    for _ in 0..iters {
                        scratch.copy_from_slice(wire);
                        let rec = rx.open_in_place(&mut scratch).unwrap();
                        sink ^= rec.pn ^ rec.payload.len() as u64;
                    }
                    black_box(sink);
                    eprintln!("H3400_BENCH round={} mode=xor_obfs_vec op=open payload={} iters={} ns_per_packet={:.1}",
                        round, n, iters, t.elapsed().as_nanos() as f64 / iters as f64);
                }
            }
        }
    }
}
