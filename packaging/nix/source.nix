{ lib }:
let
  root = ../..;
in
# Only what cargo reads, so editing packaging, the site or the flake doesn't
# rebuild Aurora. docs/ is here because crates/themes embeds its examples.
lib.fileset.toSource {
  inherit root;
  fileset = lib.fileset.unions [
    (root + "/Cargo.toml")
    (root + "/Cargo.lock")
    (root + "/apps")
    (root + "/assets")
    (root + "/crates")
    (root + "/docs")
    (root + "/vendor")
    (root + "/xtask")
  ];
}
