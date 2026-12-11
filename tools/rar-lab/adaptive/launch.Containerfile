FROM debian@sha256:362e64223cc0da95422b3b13c045186fc0a81250e765d31c025fbddf257f6143
COPY packages.lock /opt/inputs/packages.lock
COPY pool/ /opt/inputs/pool/
RUN set -eu; cd /opt/inputs; sha256sum --strict -c packages.lock; \
    while read -r hash file; do dpkg-deb --fsys-tarfile "$file" | tar --keep-directory-symlink -C / -xf -; done < packages.lock; \
    ldconfig; \
    sha256sum /usr/bin/python3.11 /usr/bin/qemu-system-x86_64 /usr/bin/qemu-system-aarch64 \
      /usr/share/OVMF/OVMF_CODE.fd /usr/share/OVMF/OVMF_VARS.fd > /opt/identities.sha256
ENV PATH=/usr/bin:/bin LC_ALL=C
USER 65532:65532
WORKDIR /tmp
