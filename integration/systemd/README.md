# Unit systemd --user per `umbriel-fz`

Avvia il daemon Noctalia-Umbriel FancyZones automaticamente all'accesso,
una sola volta per sessione utente.

## Installazione

```bash
# 1. Copia la unit nella directory utente di systemd
mkdir -p ~/.config/systemd/user
cp integration/systemd/umbriel-fz.service ~/.config/systemd/user/

# 2. Ricarica systemd e attiva il daemon
systemctl --user daemon-reload
systemctl --user enable --now umbriel-fz.service

# 3. Verifica
systemctl --user status umbriel-fz.service
fzctl ping        # deve rispondere "pong"
```

## Comandi utili

```bash
systemctl --user stop umbriel-fz.service        # ferma
systemctl --user start umbriel-fz.service       # riavvia
systemctl --user disable umbriel-fz.service     # disattiva all'avvio
journalctl --user -u umbriel-fz.service -f      # log in tempo reale
```

## Note

- `ExecStart=%h/.local/bin/umbriel-fz daemon`: `%h` è la home dell'utente,
  quindi il binario deve essere installato in `~/.local/bin/`
  (lo fa `integration/install.sh`).
- `Restart=on-failure` + `RestartSec=2`: il daemon viene riavviato solo se
  esce con errore; il reconnect verso Umbriel (backoff 100 ms → 5 s) è
  gestito internamente dal daemon, non da systemd.
- Il socket del daemon è `$XDG_RUNTIME_DIR/umbriel-fz.sock` (override con
  `UMBRIEL_FZ_SOCKET`, vedi commenti nella unit).
- **Variabili d'ambiente**: le unit utente systemd non ereditano
  l'ambiente della sessione grafica. Se il daemon non trova il socket di
  Umbriel (`$UMBRIEL_SOCKET` o `$XDG_RUNTIME_DIR/umbriel-$WAYLAND_DISPLAY.sock`),
  decommenta la riga `Environment=` corrispondente nella unit, oppure importa
  le variabili nella sessione:
  `systemctl --user import-environment UMBRIEL_SOCKET WAYLAND_DISPLAY XDG_RUNTIME_DIR`.
- In alternativa all'avvio automatico, il daemon si può lanciare a mano con
  `umbriel-fz daemon` (foreground) o in background con
  `nohup umbriel-fz daemon >/dev/null 2>&1 &`.