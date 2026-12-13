# Line G's rig image (ADR-0014): the puzzle image with oh-my-pi added, nothing else changed, so
# the other lines' image stays as it is. Built on dev and loaded on BladeRunner14 by hand:
#
#   docker build -t af-puzzle:omp images/puzzle-omp
#   docker save af-puzzle:omp | gzip -1 | ssh <laptop> 'gunzip | docker load'
#
# The checksum is the release's SHA256SUMS.txt entry for omp-linux-x64, read 2026-12-06.
ARG BASE=af-puzzle:stage0
FROM ${BASE}
ARG OMP_VERSION=19.1.1
USER root
ADD --checksum=sha256:04e9490f9394da6d6804474cc2e41eb3d18f8e26215df4b34bdd4ad4c0d8a401 \
    https://github.com/can1357/oh-my-pi/releases/download/v${OMP_VERSION}/omp-linux-x64 /usr/local/bin/omp
RUN chmod 755 /usr/local/bin/omp
# rust-analyzer for omp's language server, which a class turns on with `lsp = true` (B-101); line G
# keeps it off. Added 2026-12-13 for the laptop test's full-featured arm.
RUN rustup component add rust-analyzer && rust-analyzer --version
USER rig
RUN omp --version
