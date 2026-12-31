# Called from Rust by name only, so R8 sees no use of it (rustls-platform-verifier's README).
-keep, includedescriptorclasses class org.rustls.platformverifier.** { *; }
