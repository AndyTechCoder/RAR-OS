FROM rust:1.95.0@sha256:f49565f188ee00bc2a18dd418183f2c5f23ef7d6e691890517ed341a598f67c3
COPY rust.sha256 *.tar.xz /opt/inputs/
RUN set -eu; cd /opt/inputs; sha256sum --strict -c rust.sha256; \
    root="$(rustc --print sysroot)"; \
    while read -r hash file; do \
        tar -xJf "$file" -C /tmp; \
        "/tmp/${file%.tar.xz}/install.sh" --prefix="$root" --disable-ldconfig; \
    done < rust.sha256; \
    sha256sum "$root/bin/rustc" "$root/lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld" \
      /usr/bin/cc /usr/bin/ld /usr/bin/as /usr/bin/python3 > /opt/identities.sha256
ENV PATH=/usr/local/rustup/toolchains/1.95.0-x86_64-unknown-linux-gnu/bin:/usr/bin:/bin LC_ALL=C SOURCE_DATE_EPOCH=1785715200
USER 65532:65532
WORKDIR /tmp
