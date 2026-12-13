# The Linux desktop build (ADR-027 § 5): the release's fluffmind-linux-x64-desktop archive,
# patched against nixpkgs' WebKitGTK, so `fluffmind` opens its own window on NixOS.
# Version and hash: fluffmind-desktop.json, bumped by scripts/bump-formula.sh (RELEASING.md).
{ lib, stdenv, fetchurl, autoPatchelfHook, wrapGAppsHook3, webkitgtk_4_1, gtk3, libsoup_3, glib-networking }:

let
  release = lib.importJSON ./fluffmind-desktop.json;
in
stdenv.mkDerivation {
  pname = "fluffmind-desktop";
  inherit (release) version;

  src = fetchurl {
    url = "https://github.com/chatondearu/fluffmind/releases/download/v${release.version}/fluffmind-linux-x64-desktop.tar.gz";
    inherit (release) sha256;
  };
  # The archive holds bin/ and share/ at its top, no single folder.
  sourceRoot = ".";

  nativeBuildInputs = [ autoPatchelfHook wrapGAppsHook3 ];
  buildInputs = [ webkitgtk_4_1 gtk3 libsoup_3 glib-networking stdenv.cc.cc.lib ];

  installPhase = ''
    runHook preInstall
    mkdir -p $out
    cp -r bin share $out/
    # The archive's entry runs `fluffmind` from PATH; here it is this package's.
    substituteInPlace $out/share/applications/io.github.chatondearu.fluffmind.desktop \
      --replace-fail "Exec=fluffmind" "Exec=$out/bin/fluffmind"
    runHook postInstall
  '';

  meta = {
    description = "Self-hostable, git-backed notes: the fluffmind binary with its native window";
    homepage = "https://github.com/chatondearu/fluffmind";
    license = lib.licenses.mit;
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
    platforms = [ "x86_64-linux" ];
    mainProgram = "fluffmind";
  };
}
