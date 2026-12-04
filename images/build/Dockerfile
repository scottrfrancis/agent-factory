# The factory's build image (stage 0), and with `--target toolchain` the gate's image.
# Rust 1.100.0 on Debian bookworm: glibc 2.36, no newer than the hosts' 2.39, so binaries
# built here run on dev.local and hasami. Cargo runs offline against the vendored crate set.
#
#   docker build --target toolchain -t af-toolchain:stage0 images/build
#   docker build --target build     -t af-build:stage0     images/build

FROM rust:1.100.0-slim-bookworm@sha256:bb875b0f8ce726053e259034848c471840e96bfe591fd52556178ae9a05e6126 AS toolchain
RUN apt-get update \
 && apt-get install -y --no-install-recommends git ca-certificates \
 && rm -rf /var/lib/apt/lists/*
# cargo-mutants for the gate's mutation report (plan: Gate). It installs from crates.io, so it
# goes in before the vendored source and offline mode are configured below.
ARG CARGO_MUTANTS_VERSION=27.1.0
RUN cargo install --locked "cargo-mutants@${CARGO_MUTANTS_VERSION}" \
 && rm -rf "$CARGO_HOME/registry" "$CARGO_HOME/git"
COPY vendor-set/ /opt/vendor-set/
RUN cd /opt/vendor-set \
 && cargo vendor --locked --versioned-dirs /opt/vendor > /tmp/vendor.toml \
 && { cat /tmp/vendor.toml; printf '\n[net]\noffline = true\n'; } >> "$CARGO_HOME/config.toml" \
 && rm -rf /opt/vendor-set/target "$CARGO_HOME/registry" /tmp/vendor.toml
ARG UID=1000
ARG GID=1000
RUN groupadd -g "$GID" rig && useradd -m -u "$UID" -g "$GID" -s /bin/bash rig
USER rig
WORKDIR /work

FROM toolchain AS build
USER root
COPY --from=node:22-bookworm-slim@sha256:be979e5523c76fa4d5ca4ebd3099078f220aa47ec39c48ad5b5df9314debd6eb /usr/local/bin/node /usr/local/bin/node
COPY --from=node:22-bookworm-slim@sha256:be979e5523c76fa4d5ca4ebd3099078f220aa47ec39c48ad5b5df9314debd6eb /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm
ARG CLAUDE_CODE_VERSION=2.1.336
RUN npm install -g "@anthropic-ai/claude-code@${CLAUDE_CODE_VERSION}" \
 && npm cache clean --force
# No update checks, telemetry or error reports: the rig network blocks them anyway.
ENV DISABLE_AUTOUPDATER=1 \
    DISABLE_TELEMETRY=1 \
    DISABLE_ERROR_REPORTING=1 \
    CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1
COPY --chown=rig:rig claude-settings.json /home/rig/.claude/settings.json
USER rig
WORKDIR /work
