#!/usr/bin/env bash
# Creates sparse image files for tests (never touches real disks). Usage: make-test-disks.sh <dir>
set -euo pipefail
DIR=${1:?usage: $0 <dir>}; mkdir -p "$DIR"
truncate -s 64M "$DIR/empty.img"
truncate -s 128M "$DIR/gpt-ext4.img"
sfdisk -q "$DIR/gpt-ext4.img" <<<'label: gpt
start=2048, size=100MiB, type=linux'
echo "$DIR"
