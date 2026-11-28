{
  lib,
  stdenv,
  fetchurl,
  dpkg,
  autoPatchelfHook,
  openssl,
  libxkbcommon,
  pipewire,
  wayland,
  libGL,
  vulkan-loader,
}:

let
  pname = "lumine-capture";
  version = "0.5.0";

  # Select the correct .deb based on architecture
  debArch = if stdenv.hostPlatform.isAarch64 then "arm64" else "amd64";
  debUrl = "https://github.com/Netflate/LumineCapture/releases/download/v${version}/lumine-capture_${version}-1_${debArch}.deb";

  # Hashes for each architecture
  debHashes = {
    amd64 = "sha256-G42lJEGvUi5pyJxQxAtLIIa3L0JoEuWZ/Q1j5tbjJE4=";
    arm64 = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
  };

  debHash = debHashes.${debArch};
in
stdenv.mkDerivation {
  inherit pname version;

  src = fetchurl {
    url = debUrl;
    hash = debHash;
  };

  nativeBuildInputs = [
    dpkg
    autoPatchelfHook
  ];

  # Linked directly by the binary (libstdc++/libgcc_s come from cc.lib)
  buildInputs = [
    stdenv.cc.cc.lib
    openssl
    libxkbcommon
    pipewire
  ];

  runtimeDependencies = [
    wayland
    libGL
    vulkan-loader
    libxkbcommon
  ];

  unpackPhase = ''
    runHook preUnpack
    dpkg-deb -x $src .
    runHook postUnpack
  '';

  installPhase = ''
    runHook preInstall

    install -Dm755 usr/bin/lumine-capture $out/bin/lumine-capture

    install -Dm644 usr/share/applications/lumine-capture.desktop \
      $out/share/applications/lumine-capture.desktop
    substituteInPlace $out/share/applications/lumine-capture.desktop \
      --replace-fail 'Exec=/usr/bin/lumine-capture' "Exec=$out/bin/lumine-capture"

    cp -r usr/share/icons $out/share/
    cp -r usr/share/gnome-shell $out/share/

    install -Dm644 usr/share/doc/lumine-capture/LICENSE-MIT \
      usr/share/doc/lumine-capture/LICENSE-APACHE \
      usr/share/doc/lumine-capture/LICENSE-OFL-Inter.txt \
      -t $out/share/licenses/lumine-capture
    install -Dm644 usr/share/doc/lumine-capture/lumine-capture-shortcuts-kde.kksrc \
      -t $out/share/doc/lumine-capture

    runHook postInstall
  '';

  meta = {
    description = "Fast, lightweight Wayland screenshot and annotation tool with built-in OCR";
    homepage = "https://github.com/Netflate/LumineCapture";
    license = with lib.licenses; [
      mit
      asl20
      ofl
    ];
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
    platforms = [
      "x86_64-linux"
      "aarch64-linux"
    ];
    mainProgram = "lumine-capture";
  };
}
