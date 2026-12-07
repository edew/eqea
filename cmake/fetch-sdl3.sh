#!/bin/sh
# Print the path of an SDL3 source tree, fetched by cargo as the sdl3-src
# crate (the source the sdl3 Rust crate's bundled build compiles).
# usage: fetch-sdl3.sh WORKDIR VERSION
set -e
dir=$1 ver=$2
mkdir -p "$dir/src"
cat >"$dir/Cargo.toml" <<EOF
[package]
name = "sdl3-fetch"
version = "0.0.0"
edition = "2021"
publish = false

[dependencies]
sdl3-src = "=$ver"
EOF
: >"$dir/src/lib.rs"
cargo fetch --quiet --manifest-path "$dir/Cargo.toml" >&2
cargo metadata --format-version 1 --manifest-path "$dir/Cargo.toml" |
	python3 -I -c '
import json, os, sys
for p in json.load(sys.stdin)["packages"]:
    if p["name"] == "sdl3-src":
        print(os.path.join(os.path.dirname(p["manifest_path"]), "SDL"), end="")
'
