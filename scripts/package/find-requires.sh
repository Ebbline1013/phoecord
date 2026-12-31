#!/bin/sh
# What the .rpm needs, for `cargo generate-rpm --auto-req`: rpm's own search over every file
# in the package. The file names come on stdin, one a line; the names of what they need go
# to stdout.
exec /usr/lib/rpm/find-requires
