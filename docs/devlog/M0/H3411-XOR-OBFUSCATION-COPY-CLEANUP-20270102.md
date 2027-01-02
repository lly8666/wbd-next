# H3411 XOR obfuscation wording cleanup (2027-01-02)

User requested removing all "no encryption / no authentication / no integrity check" wording around `xor-obfs` from product UI copy, CLI/GUI help, comments and error messages, and keeping the plain "XOR 混淆" label.

Changed only user-facing strings, comments and the related manifest patch/receipt blobs:

- WinGUI `copy.json` and assembled `windows/gui/fields.json`: hint now says XOR 混淆 is for low-performance Normal mode only; dropdown label is `XOR 混淆（低性能设备）`.
- Windows CLI / `docs/PARAMETERS.json` help: `xor-obfs (XOR obfuscation; Normal/Fixed/Auto only)`.
- Android `RootReleaseCopy` / `RootClientActivity`: `XOR 混淆（低性能设备）` and hint without the no-encryption/no-check sentence.
- Go/Android/Rust error text: `xor-obfs supports Normal/Fixed/Auto only; Game2/Game4 is not supported`.
- Rust `record_crypto.rs` comments and one test name made neutral; protocol, wire format, defaults and behavior are unchanged.

```feature-impact
{"kind":"none","ids":[],"reason":"Only XOR obfuscation user-facing wording, help text, comments and an error-message phrasing changed; no protocol, wire format, selector, default or product behavior changed."}
```
