#!/usr/bin/env bash
# Prepares a fresh Ubuntu VPS (x86 or ARM) to run the game server containers.
# Usage: sudo ./vps-setup.sh
set -euo pipefail

PORTS="7777:7800"

if ! command -v docker >/dev/null; then
  curl -fsSL https://get.docker.com | sh
fi

if command -v ufw >/dev/null && ufw status | grep -q "Status: active"; then
  ufw allow OpenSSH
  ufw allow ${PORTS}/udp
fi

# Oracle Cloud Ubuntu images ship iptables rules that reject unknown traffic.
if iptables -C INPUT -p udp --dport ${PORTS} -j ACCEPT 2>/dev/null; then
  :
else
  iptables -I INPUT 1 -p udp --dport ${PORTS} -j ACCEPT
  if command -v netfilter-persistent >/dev/null; then
    netfilter-persistent save
  fi
fi

echo "Done. Also open UDP ${PORTS} in your cloud provider's firewall (Oracle: VCN security list)."
echo "Then: export LARP_IMAGE=ghcr.io/<user>/<repo>/game-server:latest && docker compose up -d"
