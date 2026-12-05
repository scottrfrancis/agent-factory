# The puzzle rigs' image, and with `--target toolchain` the image the gate rebuilds a rig's
# answer in. Same pinned bases as images/build. Cargo runs offline against the puzzle crate set
# only (AI-006): itertools, regex and rustc-hash, so every rig writes its own searches.
#
#   docker build --target toolchain -t af-puzzle-toolchain:stage0 images/puzzle
#   docker build --target rig       -t af-puzzle:stage0           images/puzzle
#
# A rig reaches only the LiteLLM proxy (`litellm:4000` on af-rigs). Claude Code gets its proxy
# key as ANTHROPIC_API_KEY and ANTHROPIC_BASE_URL; pi gets ANTHROPIC_API_KEY for its built-in
# Anthropic provider, which pi-models.json points at the proxy, and LITELLM_API_KEY for the
# `litellm` provider that serves the local and Ollama cloud models. Codex reads the same
# LITELLM_API_KEY through codex-config.toml, which makes the proxy its only provider.

FROM rust:1.100.0-slim-bookworm@sha256:bb875b0f8ce726053e259034848c471840e96bfe591fd52556178ae9a05e6126 AS toolchain
RUN apt-get update \
 && apt-get install -y --no-install-recommends git ca-certificates \
 && rm -rf /var/lib/apt/lists/*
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

FROM toolchain AS rig
USER root
COPY --from=node:22-bookworm-slim@sha256:be979e5523c76fa4d5ca4ebd3099078f220aa47ec39c48ad5b5df9314debd6eb /usr/local/bin/node /usr/local/bin/node
COPY --from=node:22-bookworm-slim@sha256:be979e5523c76fa4d5ca4ebd3099078f220aa47ec39c48ad5b5df9314debd6eb /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm
ARG CLAUDE_CODE_VERSION=2.1.336
ARG PI_VERSION=0.73.1
ARG CODEX_VERSION=0.174.0
RUN npm install -g "@anthropic-ai/claude-code@${CLAUDE_CODE_VERSION}" "@mariozechner/pi-coding-agent@${PI_VERSION}" "@openai/codex@${CODEX_VERSION}" \
 && npm cache clean --force
# No update checks, telemetry or error reports: the rig network blocks them anyway.
ENV DISABLE_AUTOUPDATER=1 \
    DISABLE_TELEMETRY=1 \
    DISABLE_ERROR_REPORTING=1 \
    CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1
COPY --chown=rig:rig claude-settings.json /home/rig/.claude/settings.json
COPY --chown=rig:rig pi-models.json /home/rig/.pi/agent/models.json
COPY --chown=rig:rig codex-config.toml /home/rig/.codex/config.toml
USER rig
WORKDIR /work
