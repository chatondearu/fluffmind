# `nix develop .#android`: the tools of RELEASING.md § Android, so that
# `scripts/android-signing.mjs` builds and signs the APK on NixOS. x86_64-linux only (the NDK).
# The flake's nixpkgs has other versions of Gradle, sops, age and Rust than the ones pinned for
# the app: those four are fetched here, by hash. Move them with CI and `mise.toml`.
{ nixpkgs, system }:
let
  # The Android SDK is unfree and has its own licence, accepted here (maintainer's decision):
  # this nixpkgs instance is for this shell alone.
  pkgs = import nixpkgs {
    inherit system;
    config = {
      allowUnfree = true;
      android_sdk.accept_license = true;
    };
  };
  inherit (pkgs) lib;

  ndkVersion = builtins.head (builtins.match ".*\nfluffmind\\.ndkVersion=([0-9.]+)\n.*"
    (builtins.readFile ../android/gradle.properties));
  # What the Android Gradle plugin 8.13 uses by default, and the newest for `apksigner`.
  agpBuildTools = "35.0.0";
  androidSdk = (pkgs.androidenv.composeAndroidPackages {
    platformVersions = [ "36" ];
    buildToolsVersions = [ agpBuildTools "36.0.0" ];
    includeNDK = true;
    ndkVersions = [ ndkVersion ];
    includeCmake = false;
    includeEmulator = false;
    includeSystemImages = false;
    includeSources = false;
  }).androidsdk;
  sdkRoot = "${androidSdk}/libexec/android-sdk";

  jdk = pkgs.jdk17;

  # .github/workflows/android.yml (`gradle-version`).
  gradle = pkgs.gradle-packages.mkGradle {
    version = "8.13";
    hash = "sha256:20f1b1176237254a6fc204d8434196fa11a4cfb387567519c61556e8710aed78";
    defaultJava = jdk;
  };

  # .github/workflows/android.yml and mise.toml (`rust`). The date of the URL and the hashes
  # (`xz_hash`) come from https://static.rust-lang.org/dist/channel-rust-<version>.toml.
  rust =
    let
      version = "1.99.1";
      component = name: target: sha256: pkgs.fetchurl {
        url = "https://static.rust-lang.org/dist/2026-10-15/${name}-${version}-${target}.tar.xz";
        inherit sha256;
      };
      host = "x86_64-unknown-linux-gnu";
    in
    pkgs.stdenv.mkDerivation {
      pname = "rust-android";
      inherit version;
      srcs = [
        (component "rustc" host "2ff05ff9c08a90861e7f6e4065b40a8b87463b4576186fd613871c3e37f2091f")
        (component "cargo" host "53f3521949404d595efb06a55c12c5658d4ed1c75566f33d3d514eaebe70bd8a")
        (component "rust-std" host "109b074225bf5b9ea3820890876bfdf4ed161adbfaf94b2b4b5984c85ee5d958")
        (component "rust-std" "aarch64-linux-android" "7463b06bb5f734c02d3bac967538b4de4da910fb90668398bc21b10b5620e35d")
        (component "rust-std" "x86_64-linux-android" "48132cd1f40a8112345ead45e8483495ab48285f152100f3ae1b1190bed4d8d4")
      ];
      sourceRoot = ".";
      nativeBuildInputs = [ pkgs.autoPatchelfHook ];
      buildInputs = [ pkgs.stdenv.cc.cc.lib pkgs.zlib ];
      dontConfigure = true;
      dontBuild = true;
      installPhase = ''
        for installer in */install.sh; do
          bash "$installer" --prefix="$out" --disable-ldconfig
        done
      '';
      # The Android standard libraries are the phone's: never patched or stripped.
      dontStrip = true;
      dontAutoPatchelf = true;
      postFixup = ''
        autoPatchelf "$out/bin" "$out/libexec" "$out"/lib/*.so* "$out/lib/rustlib/${host}"
      '';
    };

  # mise.toml (`sops`, `age`): the releases' own static binaries.
  sops = pkgs.stdenvNoCC.mkDerivation {
    pname = "sops";
    version = "3.13.3";
    src = pkgs.fetchurl {
      url = "https://github.com/getsops/sops/releases/download/v3.13.3/sops-v3.13.3.linux.amd64";
      # As in the release's sops-v3.13.3.checksums.txt.
      sha256 = "e5bec3346a873ae91d871550f3e698c1aad962aff462a080e40f25fde17fef6b";
    };
    dontUnpack = true;
    installPhase = ''install -Dm755 "$src" "$out/bin/sops"'';
  };
  age = pkgs.stdenvNoCC.mkDerivation {
    pname = "age";
    version = "1.3.2";
    src = pkgs.fetchurl {
      url = "https://github.com/FiloSottile/age/releases/download/v1.3.2/age-v1.3.2-linux-amd64.tar.gz";
      hash = "sha256-y+JABmg/jrZpJmFiiUuaUioa9S8mZfvGOkuwMu0mrBA=";
    };
    installPhase = ''install -Dm755 -t "$out/bin" age age-keygen'';
  };
in
pkgs.mkShell {
  packages = [
    jdk
    gradle
    androidSdk
    rust
    sops
    age
    pkgs.nodejs_22
    pkgs.pnpm
    pkgs.git
    pkgs.gh
  ];

  JAVA_HOME = jdk.home;
  ANDROID_HOME = sdkRoot;
  ANDROID_NDK_HOME = "${sdkRoot}/ndk/${ndkVersion}";
  # The aapt2 the Android Gradle plugin downloads does not run on NixOS: use the SDK's.
  GRADLE_OPTS = "-Dorg.gradle.project.android.aapt2FromMavenOverride=${sdkRoot}/build-tools/${agpBuildTools}/aapt2";
}
