#!/bin/bash
#
# Personal and Educational Free License (PEF License / PEFL)
# Version 1.0 - 2026-05-26
# Copyright (c) 2026 Rubens Rainelli
#
# Contact Details:
#   Email: rubens@rainelli.it
#   GitHub: https://github.com/RubensRainelli/
#   Tel: (+39) 342 811 5882
#
# Personal and educational free use permitted.
# Corporate, business or enterprise use prohibited without written authorization and fee.
# The full license can be found in the LICENSE file.
#
# accept-eula.sh — Clausola 3 PEFL: approvazione EULA da terminale.
#
# Adattato dal template ufficiale
# https://github.com/RubensRainelli/pefl-license-spec
# (templates/pefl-license-approval-cli.sh).
#
# La Clausola 3 richiede che la licenza sia visibile e approvata
# esplicitamente dall'utente a ogni avvio, oppure al massimo ogni 7 giorni se
# esiste persistenza locale della data di approvazione. Questo script è il
# canale "da terminale" di quella persistenza: condivide lo STESSO file di
# stato del plugin Noctalia e della logica Rust del daemon:
#
#   $XDG_STATE_HOME/umbriel-fancy-zones/eula-approval.json
#   (fallback: $HOME/.local/state/umbriel-fancy-zones/eula-approval.json)
#
# formato: {"accepted_at": <unix-secs>, "version": "PEFL-1.0"}
#
# Uso:
#   scripts/accept-eula.sh          # mostra la licenza e chiede approvazione
#   scripts/accept-eula.sh --check  # esce 0 se approvato entro 7 giorni, 1 altrimenti
#
set -euo pipefail

MAX_AGE=$((7 * 24 * 60 * 60)) # 7 giorni in secondi (Clausola 3 PEFL)

state_home="${XDG_STATE_HOME:-$HOME/.local/state}"
STATE_FILE="$state_home/umbriel-fancy-zones/eula-approval.json"

# Estrae accepted_at (numero intero) dal file JSON; stampa vuoto se assente/corrotto.
read_accepted_at() {
	if [ -f "$STATE_FILE" ]; then
		grep -o '"accepted_at"[[:space:]]*:[[:space:]]*[0-9]\+' "$STATE_FILE" 2>/dev/null \
			| grep -o '[0-9]\+$' || true
	fi
}

# true se l'approvazione esistente è valida (0-7 giorni fa).
approval_valid() {
	local last_accepted
	last_accepted="$(read_accepted_at)"
	if [[ "$last_accepted" =~ ^[0-9]+$ ]]; then
		local current_time
		current_time="$(date +%s)"
		local age=$((current_time - last_accepted))
		if [ "$age" -ge 0 ] && [ "$age" -lt "$MAX_AGE" ]; then
			return 0
		fi
	fi
	return 1
}

write_approval() {
	mkdir -p "$(dirname "$STATE_FILE")"
	local tmp="$STATE_FILE.tmp"
	printf '{"accepted_at":%s,"version":"PEFL-1.0"}\n' "$(date +%s)" > "$tmp"
	mv "$tmp" "$STATE_FILE"
}

show_license_and_prompt() {
	echo -e "\033[1;31m============================================================\033[0m"
	echo -e "\033[1;37m        Personal and Educational Free License (PEFL) v1.0\033[0m"
	echo -e "\033[1;31m============================================================\033[0m"
	echo -e "Copyright (c) 2026 Rubens Rainelli"
	echo -e "Official Specification: https://github.com/RubensRainelli/pefl-license-spec"
	echo -e "Author Contact: rubens@rainelli.it\n"
	echo -e "\033[1;33mTERMS OF USE:\033[0m"
	echo -e "  * 🟢 FREE for Personal & Educational use."
	echo -e "  * 🔴 STRICTLY PROHIBITED for Corporate, Professional, or Business use"
	echo -e "    without written authorization and fee payment."
	echo -e "  * 🔴 Excludes places of worship and religious organizations (corporate use).\n"
	echo -e "For full terms, see: https://github.com/RubensRainelli/pefl-license-spec"
	echo -e "\033[1;31m============================================================\033[0m"

	read -r -p "Do you accept the terms of the PEFL v1.0 license? (y/N): " choice
	case "$choice" in
	[yY] | [yY][eE][sS])
		echo -e "\033[0;32mLicense accepted.\033[0m"
		read -r -p "Remember this approval for the next 7 days? (y/N): " remember
		case "$remember" in
		[yY] | [yY][eE][sS])
			if write_approval; then
				echo -e "\033[0;37mApproval remembered for 7 days ($STATE_FILE).\033[0m"
			else
				echo -e "\033[0;33mWarning: could not write approval file; approval not persisted.\033[0m"
			fi
			;;
		*)
			rm -f "$STATE_FILE" 2>/dev/null || true
			echo -e "\033[0;37mApproval not persisted; you will be asked again at next launch.\033[0m"
			;;
		esac
		;;
	*)
		echo -e "\033[0;31mLicense rejected. Exiting.\033[0m"
		exit 1
		;;
	esac
}

if [ "${1:-}" = "--check" ]; then
	if approval_valid; then
		echo "PEFL approved (valid 7-day window): $STATE_FILE"
		exit 0
	else
		echo "PEFL not approved or approval expired."
		exit 1
	fi
fi

if approval_valid; then
	echo "PEFL already approved within the last 7 days; no prompt needed."
	exit 0
fi

show_license_and_prompt