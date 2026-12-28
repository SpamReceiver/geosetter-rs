#!/bin/bash
# Starts a Samba server like that of a simple network drive: samba.sh PORT USER [SMBD OPTIONS]
set -euo pipefail
port=$1 user=$2
shift 2
id "$user" >/dev/null 2>&1 || useradd -M "$user"
mkdir -p /srv/nas
chown "$user" /srv/nas
cat > /etc/samba/smb.conf <<CONF
[global]
  smb ports = $port
  server role = standalone server
  disable spoolss = yes
  load printers = no
[nas]
  path = /srv/nas
  read only = no
  # Neither attributes nor streams nor extended attributes, and marks kept in the mode bits.
  ea support = no
  store dos attributes = no
  map archive = yes
  hide dot files = yes
  create mask = 0664
CONF
printf 'test\ntest\n' | smbpasswd -a -s "$user"
systemctl stop smbd 2>/dev/null || true
# In the foreground smbd ends when its input does, so it gets one that does not count.
smbd "${@:--D}" </dev/null
