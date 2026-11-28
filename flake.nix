{
  description = "LumineCapture: fast, lightweight Wayland screenshot and annotation tool with built-in OCR";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];

      packageFor = system: nixpkgs.legacyPackages.${system}.callPackage ./packaging/nix/package.nix { };

      packages = builtins.listToAttrs (
        map (system: {
          name = system;
          value = {
            lumine-capture = packageFor system;
            default = packageFor system;
          };
        }) systems
      );

      overlays.default = final: _prev: {
        lumine-capture = final.callPackage ./packaging/nix/package.nix { };
      };
    in
    {
      inherit packages overlays;
    };
}
