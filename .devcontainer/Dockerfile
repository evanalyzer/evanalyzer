FROM rust:1.99-trixie AS live

# Slint debugging
RUN apt-get update && apt-get install -y \
    libxkbcommon0 \
    libgbm1 \
    libfontconfig1 \
    libinput10 \
    # X11 libraries
    libx11-6 \
    libx11-xcb1 \
    libxcb-dri3-0 \
    libxcursor1 \
    libxi6 \
    libxrandr2 \
    # Wayland libraries
    libwayland-client0 \
    libwayland-cursor0 \
    libwayland-egl1 \
    && rm -rf /var/lib/apt/lists/*


# Tools
# Every tool pinned (version + --locked): CI and the release (which signs
# with these tools in the image) get exactly what was reviewed, not the
# newest upload of a crate.

RUN rustup component add rustfmt clippy llvm-tools-preview
RUN cargo install --locked cargo-llvm-cov --version 0.9.1
RUN cargo install --locked cargo-audit --version 0.22.2
RUN cargo install --locked cargo-auditable --version 0.7.7
# cargo-about exactly 0.9.3: about.toml works around a bug of it, and another
# version may format the license list differently (ci.yml's licenses job).
RUN cargo install --locked cargo-about --version 0.9.3 --features cli
RUN cargo install --locked cargo-cyclonedx --version 0.5.9
RUN cargo install --locked cargo-outdated --version 0.19.0
RUN cargo install --locked cargo-edit --version 0.13.14
RUN cargo install --locked ssign --version 0.1.8
RUN cargo install --locked tokei --version 15.0.0

# Packaging: zip/unzip (Windows zips, signing job).
RUN apt-get update && apt-get install -y zip unzip \
    && rm -rf /var/lib/apt/lists/*

# Cross build
RUN cargo install --locked cargo-xwin --version 0.23.1
# gcc-aarch64-linux-gnu (linker for the arm64 Linux target) only on amd64:
# on arm64 the native gcc already is that.
RUN apt-get update && apt-get install -y clang llvm build-essential binutils lld mold \
    && if [ "$(dpkg --print-architecture)" = amd64 ]; then apt-get install -y gcc-aarch64-linux-gnu; fi \
    && rm -rf /var/lib/apt/lists/*
# turso (CubeCL's on-disk GPU cache) compiles a Windows version resource in its
# build script and looks for `rc.exe` on PATH; llvm-rc reads the same flags.
RUN ln -s /usr/bin/llvm-rc /usr/local/bin/rc.exe
RUN rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc aarch64-unknown-linux-gnu
RUN ldconfig
