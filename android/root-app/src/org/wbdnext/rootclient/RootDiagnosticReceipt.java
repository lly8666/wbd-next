package org.wbdnext.rootclient;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;

/**
 * App-private, bounded, credential-free native Root acceptance evidence.
 *
 * V1 stages remain fixed enum constants. A47 additionally allows only
 * explicitly ordered numeric original-Rust RAW IPv4 header diagnostics.
 * These may include numeric IPv4 endpoints and ports at user request:
 * never write credentials, tokens, TLS payload or unfiltered native stdout.
 * Diagnostics are advisory; IO errors must NOT affect original Go/Rust Stop.
 *
 * No Android framework dependency: the exact writer is host-unit-tested
 * and compiled into the official signed ARM64 Root APK.
 */
final class RootDiagnosticReceipt {
    enum Event {
        // UI-side V1: captures START failures before RootClientService exists.
        UI_OPENED,
        UI_CREDENTIAL_LOAD_FAILED,
        UI_START_TAPPED,
        UI_CREDENTIAL_SAVE_FAILED,
        UI_START_VALIDATION_REJECTED,
        UI_START_DISPATCH_REQUESTED,
        UI_START_DISPATCHED,
        UI_START_DISPATCH_FAILED,
        START_REQUESTED,
        NETWORK_RECOVERY_WAIT,
        NETWORK_RECOVERY_ATTEMPT,
        NETWORK_RECOVERY_READY,
        NETWORK_RECOVERY_EXHAUSTED,
        NETWORK_RECOVERY_TIMEOUT,
        REQUEST_MODE_NORMAL_OFF,
        REQUEST_MODE_NORMAL_FIXED,
        REQUEST_MODE_NORMAL_AUTO,
        REQUEST_MODE_GAME2_OFF,
        REQUEST_MODE_GAME2_FIXED,
        REQUEST_MODE_GAME4_OFF,
        REQUEST_MODE_GAME4_FIXED,
        START_DIAGNOSTIC_STAGES_V2,
        ROOT_SHELL_ENTERED,
        ROOT_SHELL_ROOT_UID_VERIFIED,
        ROOT_SHELL_PRIVATE_DIR_VERIFIED,
        ROOT_SHELL_OWNER_GUARD_PASSED,
        ROOT_SHELL_NATIVE_FILES_STAGED,
        ROOT_SHELL_OWNER_PID_WRITTEN,
        ROOT_SHELL_EXEC_ATTEMPTED,
        ORIGINAL_GO_ENTRY,
        ORIGINAL_GO_ARGS_REJECTED,
        ORIGINAL_GO_PARSE_FLAG_SYNTAX,
        ORIGINAL_GO_PARSE_PASSWORD_FILE,
        ORIGINAL_GO_PARSE_ROUTE_KEY_FILE,
        ORIGINAL_GO_PARSE_ROUTE_KEY_VALUE,
        ORIGINAL_GO_PARSE_INSTALLATION_ID,
        ORIGINAL_GO_PARSE_CN_GEOSITE_FILE,
        ORIGINAL_GO_PARSE_TLS_CA_FILE,
        ORIGINAL_GO_PARSE_ALL_APP_EXCLUSIONS,
        ORIGINAL_GO_PARSE_ANDROID_NETWORK_SCOPE,
        ORIGINAL_GO_PARSE_PEER_ADDRESS,
        ORIGINAL_GO_PARSE_REQUIRED_COLD_SETTINGS,
        ORIGINAL_GO_PARSE_POLICY,
        ORIGINAL_GO_PARSE_OTHER,
        ORIGINAL_GO_ARGS_ACCEPTED,
        ORIGINAL_GO_MODE_READBACK_MATCHED,
        ORIGINAL_GO_INTERFACE_FOUND,
        ORIGINAL_GO_PRE_TUN_FAILED_NETWORK,
        ORIGINAL_GO_PRE_TUN_FAILED_MODE,
        ORIGINAL_GO_PRE_TUN_FAILED_CLAT,
        ORIGINAL_GO_PRE_TUN_FAILED_PHYSICAL_DNS,
        ORIGINAL_GO_PRE_TUN_FAILED_BOOTSTRAP_DNS,
        ORIGINAL_GO_PRE_TUN_FAILED_CLAT_ROUTE,
        ORIGINAL_GO_PRE_TUN_FAILED_MTU,
        ORIGINAL_GO_PRE_TUN_FAILED_ROOT_UID,
        ORIGINAL_GO_PRE_TUN_FAILED_NETWORK_INTERFACE,
        ORIGINAL_GO_PRE_TUN_FAILED_SCOPE_SOCKET,
        ORIGINAL_GO_PRE_TUN_FAILED_SCOPE_BIND,
        ORIGINAL_GO_PRE_TUN_FAILED_SCOPE_MARK,
        ORIGINAL_GO_PRE_TUN_FAILED_MARKED_ROUTE_QUERY,
        ORIGINAL_GO_PRE_TUN_FAILED_MARKED_ROUTE_READBACK,
        ORIGINAL_GO_PRE_TUN_FAILED_MARKED_ROUTE_INTERFACE,
        ORIGINAL_GO_PRE_TUN_FAILED_MARKED_ROUTE_SOURCE,
        ORIGINAL_GO_PRE_TUN_FAILED_TUN_OPEN,
        ORIGINAL_GO_PRE_TUN_FAILED_TUN_POLICY,
        ORIGINAL_GO_PRE_TUN_FAILED_TUN_SHARED,
        ORIGINAL_GO_PARSE_MTU,
        ORIGINAL_GO_MARKED_ROUTE_VERIFIED,
        ORIGINAL_GO_COLD_IPV6_LINK_ETHERNET,
        ORIGINAL_GO_COLD_IPV6_LINK_NATIVE_L3,
        ORIGINAL_GO_COLD_IPV6_LINK_UNSUPPORTED,
        ORIGINAL_GO_COLD_IPV6_OPEN_READY,
        ORIGINAL_GO_COLD_IPV6_PATH_SOCKET_SOURCE,
        ORIGINAL_GO_COLD_IPV6_PATH_RX_FILTER_MATCH,
        ORIGINAL_GO_COLD_IPV6_PATH_RX_FRAME_REJECT,
        ORIGINAL_GO_COLD_IPV6_PATH_RX_PARSE_REJECT,
        ORIGINAL_GO_COLD_IPV6_PATH_RX_ERROR,
        ORIGINAL_GO_COLD_IPV6_PATH_PEER_SEGMENT,
        ORIGINAL_GO_COLD_IPV6_PATH_INVALID_MSS,
        ORIGINAL_GO_COLD_IPV6_PATH_NO_ESTABLISH,
        ORIGINAL_GO_COLD_IPV6_OPEN_FAILED_INTERFACE,
        ORIGINAL_GO_COLD_IPV6_OPEN_FAILED_LINK_TYPE,
        ORIGINAL_GO_COLD_IPV6_OPEN_FAILED_RX_SOCKET,
        ORIGINAL_GO_COLD_IPV6_OPEN_FAILED_RX_OPTIONS,
        ORIGINAL_GO_COLD_IPV6_OPEN_FAILED_RX_FILTER,
        ORIGINAL_GO_COLD_IPV6_OPEN_FAILED_RX_BIND,
        ORIGINAL_GO_COLD_IPV6_OPEN_FAILED_TX_SOCKET,
        ORIGINAL_GO_COLD_IPV6_OPEN_FAILED_TX_DEVICE,
        ORIGINAL_GO_COLD_IPV6_OPEN_FAILED_TX_HDRINCL,
        ORIGINAL_GO_COLD_IPV6_OPEN_FAILED_TX_SOURCE,
        ORIGINAL_GO_COLD_IPV6_OPEN_FAILED_TX_NETWORK,
        ORIGINAL_GO_MTU_READY,
        ORIGINAL_TETHER_PREFLIGHT_READY,
        ORIGINAL_TETHER_READY,
        ORIGINAL_TETHER_FAILED_DOWNSTREAM,
        ORIGINAL_TETHER_FAILED_FORWARDING,
        ORIGINAL_TETHER_FAILED_HARDWARE_OFFLOAD,
        ORIGINAL_TETHER_FAILED_BPF_OFFLOAD,
        ORIGINAL_TETHER_BPF_PAUSED,
        ORIGINAL_TETHER_BPF_RESTORED,
        ORIGINAL_TETHER_FAILED_BPF_PAUSE,
        ORIGINAL_TETHER_FAILED_BPF_RESTORE,
        ORIGINAL_TETHER_FAILED_BPF_ENABLED,
        ORIGINAL_TETHER_FAILED_BPF_UNKNOWN,
        ORIGINAL_TETHER_FAILED_HARDWARE_RESTORE,
        ORIGINAL_TETHER_HARDWARE_DISABLED,
        ORIGINAL_TETHER_HARDWARE_RESTORED,
        ORIGINAL_TETHER_FAILED_DNS_BIND,
        ORIGINAL_TETHER_FAILED_KERNEL_RULES,
        ORIGINAL_TETHER_FAILED_POSTAUTH_ROUTE,
        ORIGINAL_GO_TUN_OPEN_ATTEMPTED,
        ORIGINAL_GO_TUN_OPENED,
        // Actual app-owned secret file lstat readback before su, never
        // credential text, path, mode value, uid, PID or SELinux label.
        APP_PRIVATE_CREDENTIALS_0600_VERIFIED,
        APP_PRIVATE_CREDENTIALS_UNSAFE,
        APP_FAMILY_READY,
        APP_FAMILY_FALLBACK,
        DNS6_READY,
        SYSTEM_DNS_READY,
        SYSTEM_DNS_CACHE_FLUSHED,
        SYSTEM_DNS_CACHE_UNVERIFIED,
        DNS6_UNAVAILABLE,
        DNS4_A_REPLY,
        DNS4_AAAA_EMPTY,
        DNS4_ERROR_REPLY,
        DNS6_A_REPLY,
        DNS6_AAAA_EMPTY,
        DNS6_ERROR_REPLY,
        ADMISSION_RETURNED_TIMEOUT,
        ADMISSION_RETURNED_CANCELLED,
        ADMISSION_RETURNED_EOF,
        ADMISSION_RETURNED_OTHER,
        MANAGED_DNS_TUNNEL_READY,
        MANAGED_DNS_DIRECT_READY,
        MANAGED_DNS_DOMAIN_READY,
        MANAGED_DNS_REMOVED,
        IPV6_APP_EGRESS_GUARD_READY,
        IPV6_APP_EGRESS_GUARD_REMOVED,
        LOCAL_DNS_ROUTE_APPLIED,
        LOCAL_DNS_ROUTE_REMOVED,
        LOCAL_DNS_ROUTE_UNAVAILABLE,
        NETWORK_SCOPE_VERIFIED,
        APP_UID_GROUP_VERIFIED,
        ROOT_STAGE_REQUESTED,
        NATIVE_SOURCE_VERIFIED,
        ORIGINAL_GO_TUN_KERNEL_CONFIGURED,
        ORIGINAL_GO_RAW_SOCKET_READY,
        // Exact original Go syscall result from ClientAssociation.Start();
        // never peer authentication, TLS or data-plane success by itself.
        ORIGINAL_GO_COLD_SYN_TX_OK,
        ORIGINAL_GO_COLD_SYN_TX_PERMISSION_DENIED,
        ORIGINAL_GO_COLD_SYN_TX_NETWORK_UNREACHABLE,
        ORIGINAL_GO_COLD_SYN_TX_INVALID_ARGUMENT,
        ORIGINAL_GO_COLD_SYN_TX_SOURCE_UNAVAILABLE,
        ORIGINAL_GO_COLD_SYN_TX_BUFFER_PRESSURE,
        ORIGINAL_GO_COLD_SYN_TX_OTHER_FAILURE,
        ORIGINAL_GO_COLD_UNAUTH_RST_RX,
        ORIGINAL_GO_TCP_SYNACK_SEEN, // raw filtered candidate, not ClientAssociation acceptance
        // A33 real native cold ownership stages; fixed only and never TLS content.
        ORIGINAL_GO_ASSOC_ESTABLISHED,
        ORIGINAL_GO_COLD_PRODUCT_FAILED,
        ORIGINAL_GO_COLD_PRODUCT_PREPARED,
        ORIGINAL_GO_TLS_HANDSHAKE_ATTEMPTED,
        ORIGINAL_GO_TLS_HANDSHAKE_FAILED_TIMEOUT,
        ORIGINAL_GO_TLS_HANDSHAKE_FAILED_CERTIFICATE,
        ORIGINAL_GO_TLS_CERT_REASON_UNKNOWN_AUTHORITY,
        ORIGINAL_GO_TLS_CERT_REASON_HOSTNAME_MISMATCH,
        ORIGINAL_GO_TLS_CERT_REASON_EXPIRED,
        ORIGINAL_GO_TLS_CERT_REASON_NOT_YET_VALID,
        ORIGINAL_GO_TLS_CERT_REASON_INCOMPATIBLE_USAGE,
        ORIGINAL_GO_TLS_CERT_REASON_INVALID_CERTIFICATE,
        ORIGINAL_GO_TLS_CERT_REASON_OTHER_CERTIFICATE,
        ORIGINAL_GO_TLS_CERT_VERIFY_DISABLED,
        ORIGINAL_GO_TLS_CERT_VERIFY_ENABLED,
        ORIGINAL_GO_TLS_CERT_VERIFY_EFFECTIVE_DISABLED,
        ORIGINAL_GO_TLS_CERT_VERIFY_EFFECTIVE_ENABLED,
        ORIGINAL_GO_TLS_TRUST_SOURCE_OS_STORE,
        ORIGINAL_GO_TLS_TRUST_SOURCE_APP_PEM,
        ORIGINAL_GO_TLS_HANDSHAKE_FAILED_PEER_CLOSED,
        ORIGINAL_GO_TLS_HANDSHAKE_FAILED_OTHER,
        // A34 original FakeTCP bootstrap/RAW and TLS deadline observation.
        ORIGINAL_GO_COLD_BOOTSTRAP_PAYLOAD_TX_OK,
        // A35 exact-root owned, journal-first Android original FakeTCP RST guard.
        ORIGINAL_GO_COLD_RST_GUARD_READY,
        ORIGINAL_GO_COLD_RST_GUARD_RECOVERED,
        ORIGINAL_GO_COLD_RST_GUARD_MATCHED_RST_DROP,
        ORIGINAL_GO_COLD_RST_GUARD_NO_RST_DROP,
        ORIGINAL_GO_COLD_RST_GUARD_COUNTER_UNAVAILABLE,
        ORIGINAL_GO_COLD_RST_GUARD_STOP_CLEARED,
        ORIGINAL_GO_COLD_RST_GUARD_STOP_UNVERIFIED,
        ORIGINAL_GO_COLD_RST_GUARD_FAILED_SCOPE_CONFLICT,
        ORIGINAL_GO_COLD_RST_GUARD_FAILED_OWNER_LOCKED,
        ORIGINAL_GO_COLD_RST_GUARD_FAILED_JOURNAL_UNSAFE,
        ORIGINAL_GO_COLD_RST_GUARD_FAILED_READBACK_MISMATCH,
        ORIGINAL_GO_COLD_RST_GUARD_FAILED_CLEANUP_UNVERIFIED,
        ORIGINAL_GO_COLD_RST_GUARD_FAILED_IPTABLES_UNAVAILABLE,
        ORIGINAL_GO_COLD_RAW_PEER_PAYLOAD_RX,
        ORIGINAL_GO_COLD_BOOTSTRAP_PAYLOAD_TX_NOT_OBSERVED,
        ORIGINAL_GO_COLD_RAW_PEER_PAYLOAD_RX_NOT_OBSERVED,
        ORIGINAL_GO_COLD_BOOTSTRAP_RTO_OBSERVED,
        ORIGINAL_GO_TLS_HANDSHAKE_FAILED_DEADLINE_ELAPSED_OTHER,
        ORIGINAL_GO_TLS_HANDSHAKE_FAILED_CANCELLED,
        ORIGINAL_GO_TLS_HANDSHAKE_FAILED_BOOTSTRAP_CLOSED,
        ORIGINAL_GO_TLS_HANDSHAKE_VERIFIED,
        ORIGINAL_GO_PROTECTED_REQUEST_WRITE_FAILED,
        ORIGINAL_GO_PROTECTED_REQUEST_WRITE_OK,
        ORIGINAL_GO_PROTECTED_REPLY_FAILED_TIMEOUT,
        ORIGINAL_GO_PROTECTED_REPLY_FAILED_AUTH_REJECTED,
        ORIGINAL_GO_PROTECTED_REPLY_FAILED_VERSION_REJECTED,
        ORIGINAL_GO_PROTECTED_REPLY_FAILED_PEER_CLOSED,
        ORIGINAL_GO_PROTECTED_REPLY_FAILED_POLICY_REJECTED,
        ORIGINAL_GO_PROTECTED_REPLY_FAILED_OTHER,
        ORIGINAL_GO_PROTECTED_REPLY_PARSED,
        ORIGINAL_GO_ADMISSION_VERIFIED,
        ORIGINAL_GO_POSTAUTH_COLD_OK,
        ORIGINAL_GO_POSTAUTH_DETACH_OK,
        ORIGINAL_GO_POSTAUTH_NATIVE_COMMIT_OK,
        ORIGINAL_GO_POSTAUTH_LEASE_FIELD_OK,
        ORIGINAL_GO_POSTAUTH_LEASE_OS_OK,
        ORIGINAL_GO_POSTAUTH_NATIVE_IP_BOUND,
        ORIGINAL_GO_POSTAUTH_UNDERLAY_OK,
        ORIGINAL_GO_POSTAUTH_RAW_ATTACHED,
        ORIGINAL_GO_POSTAUTH_TUN_ATTACHED,
        // B3: native Rust ABI cold readback of the original authenticated
        // one-reader tunnel-UDP DNS subfeature, not Android netd Resolver.
        ORIGINAL_GO_POSTAUTH_TUNNEL_DNS_ENABLED,
        ORIGINAL_GO_POSTAUTH_M4_STARTED,
        ORIGINAL_GO_POSTAUTH_COLD_RTO_STOP_FAILED,
        ORIGINAL_GO_POSTAUTH_DETACH_STATE_FAILED,
        ORIGINAL_GO_POSTAUTH_GO_RX_FILTER_FAILED,
        ORIGINAL_GO_POSTAUTH_GO_RX_FILTER_OK,
        ORIGINAL_GO_POSTAUTH_GO_RX_HANDOFF_OK,
        ORIGINAL_GO_POSTAUTH_UID_ROUTE_ENTERED,
        ORIGINAL_GO_POSTAUTH_COLD_FAILED,
        ORIGINAL_GO_POSTAUTH_DETACH_FAILED,
        ORIGINAL_GO_POSTAUTH_NATIVE_PREPARE_FAILED,
        ORIGINAL_GO_POSTAUTH_NATIVE_COMMIT_FAILED,
        ORIGINAL_GO_POSTAUTH_NATIVE_OTHER_FAILED,
        ORIGINAL_GO_POSTAUTH_LEASE_FIELD_FAILED,
        ORIGINAL_GO_POSTAUTH_LEASE_ADD_FAILED,
        ORIGINAL_GO_POSTAUTH_LEASE_DEL_FAILED,
        ORIGINAL_GO_POSTAUTH_LEASE_READBACK_FAILED,
        ORIGINAL_GO_POSTAUTH_LEASE_MISMATCH,
        ORIGINAL_GO_POSTAUTH_LEASE_OS_FAILED,
        ORIGINAL_GO_POSTAUTH_NATIVE_IP_BIND_FAILED,
        ORIGINAL_GO_POSTAUTH_MTU_FAILED,
        ORIGINAL_GO_POSTAUTH_UNDERLAY_FAILED,
        ORIGINAL_GO_POSTAUTH_RAW_FAILED,
        ORIGINAL_GO_POSTAUTH_TUN_FAILED,
        ORIGINAL_GO_POSTAUTH_TUNNEL_DNS_FAILED,
        ORIGINAL_GO_POSTAUTH_PHYSICAL_DNS_ENABLED,
        ORIGINAL_GO_POSTAUTH_PHYSICAL_DNS_FAILED,
        ORIGINAL_GO_POSTAUTH_CN_DNS_SPLIT_ENABLED,
        ORIGINAL_GO_POSTAUTH_CN_DNS_SPLIT_FAILED,
        ORIGINAL_GO_POSTAUTH_HEALTH_FAILED,
        ORIGINAL_GO_POSTAUTH_M4_START_FAILED,
        ORIGINAL_GO_POSTAUTH_UID_ROUTE_FAILED,
        ORIGINAL_GO_POSTAUTH_ROUTE_FAILED_SCOPE,
        ORIGINAL_GO_POSTAUTH_ROUTE_FAILED_RECOVER_IPV6,
        ORIGINAL_GO_POSTAUTH_ROUTE_FAILED_RECOVER_TETHER,
        ORIGINAL_GO_POSTAUTH_ROUTE_FAILED_RECOVER_DNS6,
        ORIGINAL_GO_POSTAUTH_ROUTE_FAILED_RECOVER_DNS4,
        ORIGINAL_GO_POSTAUTH_ROUTE_FAILED_RECOVER_DNS_RELAY,
        ORIGINAL_GO_POSTAUTH_ROUTE_FAILED_UID_IPV4,
        ORIGINAL_GO_POSTAUTH_ROUTE_FAILED_DNS_RELAY,
        ORIGINAL_GO_POSTAUTH_ROUTE_FAILED_DNS_RELAY_ROUTE,
        ORIGINAL_GO_POSTAUTH_ROUTE_FAILED_DNS4,
        ORIGINAL_GO_POSTAUTH_ROUTE_FAILED_DNS6,
        ORIGINAL_GO_POSTAUTH_ROUTE_FAILED_TETHER,
        ORIGINAL_GO_POSTAUTH_ROUTE_FAILED_IPV6,
        ORIGINAL_GO_POSTAUTH_DNS4_READY,
        ORIGINAL_GO_POSTAUTH_DNS6_READY,
        ORIGINAL_GO_DNS6_UNAVAILABLE_NAT_PROBE,
        ORIGINAL_GO_DNS6_UNAVAILABLE_LISTEN,
        ORIGINAL_GO_DNS6_UNAVAILABLE_LINK,
        ORIGINAL_GO_DNS6_UNAVAILABLE_ADDRESS,
        ORIGINAL_GO_DNS6_UNAVAILABLE_ROUTE,
        ORIGINAL_GO_DNS6_UNAVAILABLE_NAT,
        ORIGINAL_GO_DNS6_UNAVAILABLE_RULES,
        ORIGINAL_GO_DNS6_UNAVAILABLE_READBACK,
        ORIGINAL_GO_DNS6_START_FAILED_LINK,
        ORIGINAL_GO_DNS6_START_FAILED_ADDRESS,
        ORIGINAL_GO_DNS6_START_FAILED_ROUTE,
        ORIGINAL_GO_DNS6_START_FAILED_NAT,
        ORIGINAL_GO_DNS6_START_FAILED_RULES,
        ORIGINAL_GO_DNS6_START_FAILED_READBACK,
        ORIGINAL_GO_POSTAUTH_IPV6_DROP_READY,
        ORIGINAL_GO_TETHER_RA_SUPPRESSED,
        SERVER_BOOTSTRAP_SELECTED_NETWORK_IPV4,
        SERVER_COLD_NETWORK_CHANGED,
        SERVER_COLD_DNS_RESOLUTION_FAILED,
        SERVER_COLD_NO_COMPATIBLE_PEER,
        SERVER_COLD_IPV4_SOURCE_UNAVAILABLE,
        SERVER_COLD_IPV6_SOURCE_UNAVAILABLE,
        SERVER_COLD_IPV6_CLAT_ONLY,
        SERVER_COLD_IPV6_DESTINATION_UNSUPPORTED,
        SERVER_COLD_PEER_IPV4,
        SERVER_COLD_PEER_IPV6,
        SERVER_COLD_INPUT_HOSTNAME,
        SERVER_COLD_INPUT_IPV4_LITERAL,
        SERVER_COLD_INPUT_IPV6_LITERAL,
        SERVER_COLD_NETWORK_CLAT,
        SERVER_COLD_NETWORK_WIFI,
        SERVER_COLD_NETWORK_CELLULAR,
        SERVER_COLD_NETWORK_ETHERNET,
        SERVER_COLD_PEER_NATIVE_DNS_PENDING,
        ROOT_ARGV_BUILD_FAILED,
        ROOT_SU_EXEC_PERMISSION_DENIED,
        ROOT_SU_EXEC_NOT_FOUND,
        ROOT_SU_EXEC_IO_FAILED,
        ROOT_GRANT_REQUESTED,
        ROOT_PROCESS_LAUNCHED,
        ORIGINAL_NATIVE_PHYSICAL_LOSS_DRAINED,
        ORIGINAL_NATIVE_LOSS_RECOVERY_HANDOFF,
        ORIGINAL_FEC_RECOVERED_TUN_OBSERVED,
        ORIGINAL_GAME_FEC_RECOVERED_CANDIDATE_OBSERVED,
        NATIVE_M4_RECEIPT,
        UID_ROUTE_RECEIPT,
        NATIVE_M4_AND_UID_READY,
        ORIGINAL_RUST_TUN_IPV4_SEEN,
        ORIGINAL_RUST_TUN_IPV4_REJECTED,
        ORIGINAL_RUST_APP_RAW_TX_COPIED,
        ORIGINAL_RUST_APP_REVERSE_TUN_WRITTEN,
        ORIGINAL_RUST_DNS_UDP53_TUN_SEEN,
        ORIGINAL_RUST_DNS_TCP53_TUN_SEEN,
        ORIGINAL_RUST_DNS_TUNNEL_RAW_COPIED,
        ORIGINAL_RUST_DNS_TUNNEL_REVERSE_TUN_WRITTEN,
        ORIGINAL_RUST_DNS_PHYSICAL_UDP_COPIED,
        ORIGINAL_RUST_DNS_PHYSICAL_REVERSE_TUN_WRITTEN,
        ORIGINAL_RUST_DNS_PHYSICAL_ERROR,
        ORIGINAL_RUST_DNS_CN_PHYSICAL_SENT,
        ORIGINAL_RUST_DNS_NONCN_TUNNEL_RAW_COPIED,
        ORIGINAL_RUST_DNS_TCP53_ORIGINAL_RAW_COPIED,
        ORIGINAL_RUST_DNS_PHYSICAL_TC_REPLY_TUN_WRITTEN,
        ORIGINAL_RUST_RAW_SOCKET_READABLE,
        ORIGINAL_RUST_RAW_PARSE_FAILED,
        ORIGINAL_RUST_RAW_PARSED,
        ORIGINAL_RUST_RAW_AUTHENTICATED,
        ORIGINAL_RUST_RAW_AUTH_REJECTED,
        ORIGINAL_RUST_REVERSE_TUN_WRITE_FAILED,
        ORIGINAL_RUST_TUN_ICMP_SEEN,
        ORIGINAL_RUST_TUN_TCP_SEEN,
        ORIGINAL_RUST_TUN_UDP_SEEN,
        ORIGINAL_GO_UID_ROUTE_GET_MATCHED_TUN,
        ORIGINAL_GO_UID_ROUTE_GET_MISMATCH,
        ORIGINAL_GO_UID_ROUTE_GET_UNAVAILABLE,
        AUTHENTICATED_LEASE_OS_READBACK,
        ORIGINAL_GO_RUST_HANDOFF,
        ORIGINAL_GO_UID_ROUTE_STOP_DRAINED,
        ORIGINAL_GO_RUST_STOP_JOINED,
        ROOT_PROCESS_EXIT_1,
        ROOT_PROCESS_EXIT_139,
        ROOT_PROCESS_EXIT_132,
        ROOT_PROCESS_EXIT_ZERO,
        ROOT_PROCESS_EXIT_NONZERO,
        ROOT_LAUNCH_FAILED,
        START_REFUSED,
        START_FAILED_EXACT_NETWORK,
        START_FAILED_UID_SCOPE,
        ROUTE_SCOPE_ALL_ORDINARY_APPS_IPV4,
        ROUTE_SCOPE_SELECTED_APPS_IPV4,
        ROUTE_SCOPE_SYSTEM_VPN_IPV4,
        ROUTE_SCOPE_ROOT_SYSTEM_TUN_IPV4,
        SYSTEM_TUN_READY,
        BACKGROUND_TASK_RETAINED,
        SYSTEM_DNS_PRIVATE_BIND_FAILED,
        SYSTEM_DNS_KERNEL_HOOK_FAILED,
        TETHER_AUTO_READY,
        TETHER_CONE_ACTIVE,
        TETHER_CONE_OFF,
        TETHER_CONE_UNAVAILABLE,
        TETHER_CONE_CLEANUP_PENDING,
        TETHER_PLATFORM_NETD_READY,
        TETHER_PLATFORM_NETD_UNAVAILABLE,
        TETHER_PLATFORM_PREPARED,
        TETHER_PLATFORM_CHAIN_READY,
        TETHER_PLATFORM_CHAIN_FALLBACK,
        TETHER_DNS_PORT_QUALIFIED,
        TETHER_PATH_ARMED,
        TETHER_STAGE_ARMED,
        TETHER_STAGE_UNAVAILABLE,
        TETHER_STAGE_COUNTERS_UNAVAILABLE,
        TETHER_STAGE_CLEANUP_UNAVAILABLE,
        TETHER_STAGE_ICMP_MARK_DNSBIT,
        TETHER_STAGE_ICMP_MARK_ZERO,
        TETHER_STAGE_ICMP_MARK_OTHER,
        TETHER_STAGE_ICMP_MARK_MIXED_OR_UNAVAILABLE,
        TETHER_STAGE_ICMP_MARK_FIB_UNAVAILABLE,
        TETHER_STAGE_ICMP_MARK_FIB_LOCAL,
        TETHER_STAGE_ICMP_MARK_FIB_TUN,
        TETHER_STAGE_ICMP_MARK_FIB_OTHER,
        TETHER_STAGE_ICMP_NO_RAW,
        TETHER_STAGE_ICMP_RAW,
        TETHER_STAGE_ICMP_RAW_END,
        TETHER_STAGE_ICMP_PRE,
        TETHER_STAGE_ICMP_PRE_END,
        TETHER_STAGE_ICMP_DNS_PRE,
        TETHER_STAGE_ICMP_DNS_END,
        TETHER_STAGE_ICMP_NONZERO_END,
        TETHER_STAGE_ICMP_INPUT,
        TETHER_STAGE_ICMP_INPUT_ORIG,
        TETHER_STAGE_ICMP_INPUT_DNS,
        TETHER_STAGE_ICMP_FORWARD,
        TETHER_STAGE_ICMP_FORWARD_TUN,
        TETHER_STAGE_ICMP_FORWARD_ORIG,
        TETHER_STAGE_ICMP_FORWARD_TUN_ORIG,
        TETHER_STAGE_TCP_NO_RAW,
        TETHER_STAGE_TCP_RAW,
        TETHER_STAGE_TCP_RAW_END,
        TETHER_STAGE_TCP_PRE,
        TETHER_STAGE_TCP_PRE_END,
        TETHER_STAGE_TCP_DNS_PRE,
        TETHER_STAGE_TCP_DNS_END,
        TETHER_STAGE_TCP_NONZERO_END,
        TETHER_STAGE_TCP_INPUT,
        TETHER_STAGE_TCP_INPUT_ORIG,
        TETHER_STAGE_TCP_INPUT_DNS,
        TETHER_STAGE_TCP_FORWARD,
        TETHER_STAGE_TCP_FORWARD_TUN,
        TETHER_STAGE_TCP_FORWARD_ORIG,
        TETHER_STAGE_TCP_FORWARD_TUN_ORIG,
        TETHER_STAGE_UDP_NO_RAW,
        TETHER_STAGE_UDP_RAW,
        TETHER_STAGE_UDP_RAW_END,
        TETHER_STAGE_UDP_PRE,
        TETHER_STAGE_UDP_PRE_END,
        TETHER_STAGE_UDP_DNS_PRE,
        TETHER_STAGE_UDP_DNS_END,
        TETHER_STAGE_UDP_NONZERO_END,
        TETHER_STAGE_UDP_INPUT,
        TETHER_STAGE_UDP_INPUT_ORIG,
        TETHER_STAGE_UDP_INPUT_DNS,
        TETHER_STAGE_UDP_FORWARD,
        TETHER_STAGE_UDP_FORWARD_TUN,
        TETHER_STAGE_UDP_FORWARD_ORIG,
        TETHER_STAGE_UDP_FORWARD_TUN_ORIG,
        TETHER_STAGE_SHARED_IP_HEADER_DELTA,
        TETHER_STAGE_SHARED_IP_ADDRESS_DELTA,
        TETHER_STAGE_SHARED_NO_ROUTE_DELTA,
        TETHER_STAGE_SHARED_RPF_DELTA,
        TETHER_STAGE_SHARED_PLATFORM_POLICY_IN_DELTA,
        TETHER_STAGE_SHARED_PLATFORM_POLICY_OUT_DELTA,
        TETHER_PATH_SELECTED_SEEN,
        TETHER_PATH_SELECTED_NONE,
        TETHER_PATH_SELECTED_UNAVAILABLE,
        TETHER_PATH_MEMBER_SEEN,
        TETHER_PATH_MEMBER_NONE,
        TETHER_PATH_MEMBER_UNAVAILABLE,
        TETHER_PATH_SOURCE_OTHER_SUBNET,
        TETHER_PATH_COUNTERS_UNAVAILABLE,
        TETHER_PATH_RAW_NONE,
        TETHER_PATH_RAW_OTHER_IF,
        TETHER_PATH_RAW_SELECTED,
        TETHER_PATH_FORWARD_NONE,
        TETHER_PATH_FORWARD_OTHER,
        TETHER_PATH_FORWARD_TUN,
        TETHER_PATH_REAL_FIB_TUN,
        TETHER_PATH_REAL_FIB_OTHER,
        TETHER_PATH_REAL_FIB_UNAVAILABLE,
        TETHER_PATH_FORWARDING_DISABLED,
        TETHER_PATH_RPF_STRICT,
        TETHER_PATH_CLEANUP_UNAVAILABLE,
        TETHER_LEGACY_PRIORITY_APPLIED,
        TETHER_V4_FIB_TUN,
        TETHER_V4_FIB_OTHER,
        TETHER_V4_FIB_UNAVAILABLE,
        TETHER_V4_FWD_NONE,
        TETHER_V4_FWD_OUT_ONLY,
        TETHER_V4_FWD_IN_ONLY,
        TETHER_V4_FWD_BOTH,
        TETHER_V4_FWD_UNAVAILABLE,
        TETHER_V4_SNAT_SEEN,
        TETHER_V4_SNAT_ZERO,
        TETHER_AUTO_ROOT_DISCOVERED,
        TETHER_AUTO_CALLBACK_FALLBACK,
        TETHER_AUTO_WAITING,
        TETHER_AUTO_UNAVAILABLE,
        TETHER_AUTO_OFF,
        TETHER_AUTO_SNAPSHOT_UNAVAILABLE,
        TETHER_AUTO_OBSERVATION_UNAVAILABLE,
        TETHER_AUTO_OFFLOAD_UNAVAILABLE,
        TETHER_AUTO_HARDWARE_ACTIVE,
        TETHER_AUTO_HARDWARE_RESTART_WAIT,
        TETHER_AUTO_HARDWARE_UNOBSERVED,
        TETHER_AUTO_HARDWARE_PREFERENCE_UNAVAILABLE,
        TETHER_AUTO_BPF_UNAVAILABLE,
        TETHER_AUTO_DNS_BIND_UNAVAILABLE,
        TETHER_AUTO_FORWARD_UNAVAILABLE,
        // The kernel private-table /32 throw was read back. This is NOT
        // proof that later Android netd routed packets to physical Wi-Fi.
        SERVER_PEER_THROW_PRIVATE_FIB_READBACK,
        ROOT_EXIT_BEFORE_GO_RAW,
        ORIGINAL_GO_EXIT_BEFORE_PEER_SYNACK,
        // A36 explicit Root UI Restore-only fixed events.
        ROOT_RESTORE_REQUESTED,
        ROOT_RESTORE_ROUTE_CLEARED,
        ROOT_RESTORE_RST_CLEARED,
        ROOT_RESTORE_COMPLETE,
        ROOT_RESTORE_FAILED,
        ROOT_RESTORE_REFUSED_LIVE_OWNER,
        STOP_REQUESTED,
        STOP_SIGNAL_STARTED,
        STOP_SIGNAL_ACCEPTED,
        STOP_SIGNAL_REFUSED,
        STOP_SIGNAL_ERROR,
        ORIGINAL_GO_GAME_NATIVE_READY,
        ORIGINAL_GO_GAME_GROUP_STOP_JOINED,
        ORIGINAL_GO_COLD_RESELECT_STOP_CONFIRMED,
        OWNER_CLEANUP_FINISHED
    }

    // A47: numeric-only forensic snapshots from the original native M4;
    // exhaustive field/order allowlist blocks native stderr/credentials.
    private static final String[] RAW_KEYS={
        "read",
        "data",
        "ack",
        "tuple",
        "ipck",
        "tcpck",
        "flags",
        "len",
        "opts",
        "ttl0",
        "other",
        "seq",
        "offer",
        "recv_err",
        "lastlen",
        "lastttl",
        "lastflags",
        "src",
        "dst",
        "sport",
        "dport",
        "errno"
    };
    private static final String[] M4_KEYS={
        "poll",
        "parse_fail",
        "parsed",
        "auth",
        "rejected",
        "writefail",
        "tun",
        "trej",
        "rawtx",
        "rtun",
        "tcp",
        "udp",
        "icmp",
        "dnsudp",
        "dnstcp",
        "dnsraw",
        "dnsrtun",
        "dnsptx",
        "dnsprx",
        "dnsperr",
        "rxerr",
        "txerr",
        "health"
    };
    static boolean safeNativeSnapshot(String raw){
        if(raw==null||raw.length()>370||
           !raw.startsWith("V4_PUBLIC_ANDROID_M4_DIAG role=client kind="))return false;
        String body=raw.substring("V4_PUBLIC_ANDROID_M4_DIAG role=client ".length());
        String[] parts=body.split(" ",-1);
        if(parts.length==0)return false;
        String[] keys;
        if(parts[0].equals("kind=rx"))keys=RAW_KEYS;
        else if(parts[0].equals("kind=m4"))keys=M4_KEYS;
        else return false;
        // Preserve A47 and B3d reports across the B4 DNS metric addition.
        // Historical fields keep their exact order and are never invented.
        boolean oldM4=parts[0].equals("kind=m4")&&
            parts.length==M4_KEYS.length-4; // A47: five DNS counters absent
        boolean b3dM4=parts[0].equals("kind=m4")&&
            parts.length==M4_KEYS.length-2; // B3d: three physical absent
        if(parts.length!=keys.length+1&&!oldM4&&!b3dM4)return false;
        int field=1;
        for(int i=0;i<keys.length;i++){
            String key=keys[i];
            if((oldM4||b3dM4)&&(key.equals("dnsptx")||
                key.equals("dnsprx")||key.equals("dnsperr")))continue;
            if(oldM4&&(key.equals("dnsraw")||key.equals("dnsrtun")))continue;
            String prefix=key+"=";
            if(!parts[field].startsWith(prefix))return false;
            String digits=parts[field++].substring(prefix.length());
            if(digits.length()==0||digits.length()>20)return false;
            for(int j=0;j<digits.length();j++){
                char c=digits.charAt(j);
                if(c<'0'||c>'9')return false;
            }
        }
        return true;
    }
    synchronized boolean recordNativeSnapshot(String raw){
        if(!safeNativeSnapshot(raw))return false;
        final String body=raw.substring("V4_PUBLIC_ANDROID_M4_DIAG role=client ".length());
        return appendReceipt((Long.toString(System.currentTimeMillis())+
            "|NATIVE_M4_DIAG "+body+"\n").getBytes(StandardCharsets.US_ASCII),450);
    }
    // B6 is a separate additive receipt. Never change the historical
    // 18/20/23-number M4 wire accepted by A47/B3d/B4 report export.
    private static final String B6_PREFIX=
        "V4_PUBLIC_ANDROID_DNS_B6_DIAG role=client ";
    private static final String[] B6_KEYS={"cnptx","noncnraw","tcpraw","ptctun"};
    static boolean safeDNSB6Snapshot(String raw){
        if(raw==null||raw.length()>140||!raw.startsWith(B6_PREFIX))return false;
        String[] parts=raw.substring(B6_PREFIX.length()).split(" ",-1);
        if(parts.length!=B6_KEYS.length)return false;
        for(int i=0;i<parts.length;i++){
            String prefix=B6_KEYS[i]+"=";
            if(!parts[i].startsWith(prefix))return false;
            String digits=parts[i].substring(prefix.length());
            if(digits.isEmpty()||digits.length()>20)return false;
            for(int j=0;j<digits.length();j++){
                char c=digits.charAt(j);
                if(c<'0'||c>'9')return false;
            }
        }
        return true;
    }
    synchronized boolean recordDNSB6Snapshot(String raw){
        if(!safeDNSB6Snapshot(raw))return false;
        String body=raw.substring(B6_PREFIX.length());
        return appendReceipt((Long.toString(System.currentTimeMillis())+
            "|NATIVE_DNS_B6_DIAG "+body+"\n").getBytes(StandardCharsets.US_ASCII),230);
    }
    static final String POSTAUTH_TOKEN="NATIVE_POSTAUTH_STAGE ";
    private static final String POSTAUTH_PREFIX="V4_PUBLIC_ANDROID_POSTAUTH_STAGE role=client ";
    private static final java.util.regex.Pattern POSTAUTH_FIELDS=java.util.regex.Pattern.compile(
        "phase=(NATIVE_LEASE_BIND|NATIVE_SHARED_TUN|NATIVE_SYSTEM_TUN|NATIVE_MTU|NATIVE_RAW_RX|NATIVE_KERNEL_TUN|"+
        "NATIVE_OPTIONS|NATIVE_LOOP|GAME_COLD_LANE|COLD_RTO_STOP|DATA_HANDOFF|REMOTE_PROOF|UID_PRECHECK|UID_APPLY|"+
        "UID_READBACK) outcome=(begin|ok|fail) elapsed_ms=(0|[1-9][0-9]{0,5})");

    static boolean safePostauthFields(String fields) {
        if(fields==null||fields.length()>80)return false;
        java.util.regex.Matcher m=POSTAUTH_FIELDS.matcher(fields);
        return m.matches()&&Integer.parseInt(m.group(3))<=600000;
    }

    static String postauthFields(String line) {
        if(line==null||line.length()>160)return null;
        int start=OriginalGoMilestones.goTimePrefix(line)?20:0;
        if(!line.startsWith(POSTAUTH_PREFIX,start))return null;
        String fields=line.substring(start+POSTAUTH_PREFIX.length());
        return safePostauthFields(fields)?fields:null;
    }

    synchronized boolean recordPostauthStage(String line) {
        String fields=postauthFields(line);
        if(fields==null)return false;
        return appendReceipt((Long.toString(System.currentTimeMillis())+"|"+POSTAUTH_TOKEN+
            fields+"\n").getBytes(StandardCharsets.US_ASCII),128);
    }

    static final String COLD6_TOKEN="NATIVE_COLD6_SAMPLE ";
    private static final String COLD6_PREFIX="V4_PUBLIC_ANDROID_COLD6_SAMPLE role=client ";
    private static final String NUMBER="(?:0|[1-9][0-9]{0,9})";
    private static final String REJECT_PAIR=NUMBER+"/"+NUMBER;
    private static final int COLD6_MAX_FIELDS=2240;
    static final int MAX_RECEIPT_LINE=2300;
    private static final String WITNESS_CORE="[0-9a-f]{16}[.][0-9a-f]{16}[.][0-9a-f]{4}[.][0-9a-f]{4}[.]"+
        "(?:20|24|28|32|36|40|44|48|52|56|60)[.]";
    private static final String WITNESS_TAP=WITNESS_CORE+"[nvpxtu][.][sb]";
    private static final String WITNESS_GO=WITNESS_CORE+"u[.][acr]";
    private static String witnessPair(String item){
        return "(?:-|"+item+"(?:,"+item+")?)";
    }
    // Bounded typed TCP option summaries only; no generic byte string.
    private static final String DETAIL_OPTION="(?:m[0-9a-f]{4}|w[0-9a-f]{2}|s|t[0-9a-f]{16}|"+
        "n[0-9a-f]{2}|k[0-9a-f]{2}|[px][0-9a-f]{18}|h[0-9a-f]{20})";
    private static final String WITNESS_FIELDS="[0-9a-f]{16}[.][0-9a-f]{16}[.](?:0|[1-9][0-9]{12})[.]"+
        "[0-9a-f]{10}[.][0-9a-f]{12}[.](?:-|"+DETAIL_OPTION+"(?:_"+DETAIL_OPTION+"){0,39})";
    private static final java.util.regex.Pattern COLD6_FIELDS=java.util.regex.Pattern.compile(
        "result=(?:established|not_established|send_error|stopped) "+
        "tap=(?:ready|unavailable|socket_error|filter_error|bind_error|read_error|limit|stats_unavailable) "+
        "ifindex="+NUMBER+" sport=[1-9][0-9]{0,4} elapsed_ms="+NUMBER+" send="+NUMBER+
        " accepted="+NUMBER+" dev_tx="+NUMBER+" dev_rx="+NUMBER+" synack="+NUMBER+" rst="+NUMBER+
        " unreachable="+NUMBER+" too_big="+NUMBER+" time_exceeded="+NUMBER+
        " param_problem="+NUMBER+" dropped="+NUMBER+
        "(?: rx_frame="+REJECT_PAIR+" rx_ip_header="+REJECT_PAIR+" rx_ip_length="+REJECT_PAIR+
        " rx_tcp_header="+REJECT_PAIR+" rx_tcp_checksum="+REJECT_PAIR+" rx_local="+REJECT_PAIR+
        " rx_other="+REJECT_PAIR+" rx_exact_reject_synack="+NUMBER+")?"+
        "(?: tap_w="+witnessPair(WITNESS_TAP)+" go_w="+witnessPair(WITNESS_GO)+
        "(?: tap_f="+witnessPair(WITNESS_FIELDS)+" go_f="+witnessPair(WITNESS_FIELDS)+
        " tap_aux="+NUMBER+"(?:/"+NUMBER+"){5})?)?");
    static boolean safeCold6Fields(String fields){
        return fields!=null&&fields.length()<=COLD6_MAX_FIELDS&&COLD6_FIELDS.matcher(fields).matches();
    }
    static String cold6Fields(String line){
        if(line==null||line.length()>COLD6_MAX_FIELDS+COLD6_PREFIX.length()+20)return null;
        int start=OriginalGoMilestones.goTimePrefix(line)?20:0;
        if(!line.startsWith(COLD6_PREFIX,start))return null;
        String fields=line.substring(start+COLD6_PREFIX.length());
        return safeCold6Fields(fields)?fields:null;
    }
    synchronized boolean recordCold6Sample(String line){
        String fields=cold6Fields(line);
        if(fields==null)return false;
        return appendReceipt((Long.toString(System.currentTimeMillis())+"|"+COLD6_TOKEN+
            fields+"\n").getBytes(StandardCharsets.US_ASCII),MAX_RECEIPT_LINE);
    }

    synchronized boolean recordNormalNativeReadback(String line){
        String typed=RootNormalFecBrief.fromNative(line);
        if(typed==null)return false;
        return appendReceipt((Long.toString(System.currentTimeMillis())+"|"+
            RootNormalFecBrief.PREFIX+typed+"\n").getBytes(StandardCharsets.US_ASCII),300);
    }
    private static final int MAX_BYTES=16384;
    private final File current;

    RootDiagnosticReceipt(File file) {
        if(file==null)throw new IllegalArgumentException("missing receipt path");
        current=file;
    }

    synchronized boolean record(Event event) {
        if(event==null)throw new IllegalArgumentException("missing event");
        final byte[] line=(Long.toString(System.currentTimeMillis())+
            "|" + event.name() + "\n").getBytes(StandardCharsets.US_ASCII);
        return appendReceipt(line,128);
    }
    private boolean appendReceipt(byte[] line,int maxLine){
        if(line.length>maxLine)return false;
        File parent=current.getParentFile();
        if(parent==null||!parent.isDirectory())return false;
        try{
            if(current.length()+line.length>MAX_BYTES){
                File previous=new File(parent,current.getName()+".previous");
                if(previous.exists()&&!previous.delete())return false;
                if(!current.renameTo(previous))return false;
            }
            try(FileOutputStream out=new FileOutputStream(current,true)){
                if(!current.setReadable(false,false)||
                   !current.setWritable(false,false)||
                   !current.setReadable(true,true)||
                   !current.setWritable(true,true))return false;
                out.write(line);
                out.getFD().sync();
            }
            return true;
        }catch(IOException|SecurityException e){
            // Logging cannot become a source of Root startup/Stop failure.
            return false;
        }
    }

    static boolean safeEventToken(String token) {
        if(token==null)return false;
        for(Event e:Event.values())if(e.name().equals(token))return true;
        return false;
    }
}
