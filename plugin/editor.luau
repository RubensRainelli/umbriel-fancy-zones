--
-- Personal and Educational Free License (PEF License / PEFL)
-- Version 1.0 - 2026-05-26
-- Copyright (c) 2026 Rubens Rainelli
--
-- Contact Details:
--   Email: rubens@rainelli.it
--   GitHub: https://github.com/RubensRainelli/
--   Tel: (+39) 342 811 5882
--
-- Personal and educational free use permitted.
-- Corporate, business or enterprise use prohibited without written authorization and fee.
-- The full license can be found in the LICENSE file.
--
-- editor.luau — editor interattivo delle zone (entry [[layer]] "editor")
--
-- Flusso:
--   daemon → bridge (evento editor.open) → noctalia.state.set("editor.open", ...)
--            + noctalia.layer.show("editor")
--   questa entry → legge lo stato, mostra la surface interattiva, gestisce
--   split/merge/divisori e invia editor.save / editor.cancel al daemon
--   (mailbox, vedi transport.luau). Il daemon chiude l'editor con l'evento
--   editor.closed → il bridge nasconde la layer.
--
-- LIMITI NOTI E WORKAROUND (documentati anche in README.md):
--
-- 1) TASTIERA: le [[layer]] di Noctalia 5.8.0 ricevono i tasti SOLO tramite
--    i controlli focusati: non esiste onKey globale per le layer (è solo dei
--    [[panel]] con capture_keys — tabella lifecycle della doc entries).
--    Workaround: un ui.input "key sink" focusato nella toolbar cattura i
--    tasti stampabili:
--      s    → split orizzontale (zona focus in due, sinistra/destra)
--      S    → split verticale   (zona focus in due, alto/basso; Shift+s)
--      d    → elimina la zona focus (con reflow: niente buchi)
--      m    → unisce la zona focus col suo sibling di split
--    Ad ogni tasto l'input viene ricreato vuoto (key nuova) così non accumula
--    testo e ri-cattura il focus; i click sulle zone ricreato l'input per
--    non perdere il focus tastiera.
--    ESC: non è un tasto stampabile (utf32=0) e il runtime dei controlli lo
--    scarta prima del key sink (lib/ui/controls/input.cpp: "Ignore non-text
--    keys that aren't handled below"). Qui è gestito in modo difensivo se
--    arriva come carattere \27; se il runtime non lo consegna, l'uscita resta
--    il pulsante Cancel (limite di piattaforma, non del plugin).
--
-- 2) FRECCE: i tasti freccia non sono stampabili, quindi non arrivano al key
--    sink. Il drag del divisore è disponibile via ui.slider (mouse) e via
--    pulsanti −/+ nella toolbar. Un eventuale supporto frecce reale richiederebbe
--    un'entry [[panel]] con capture_keys, escluso dai contratti congelati.
--
-- 3) PREVIEW: le zone sono disegnate in frazioni della usable area mappate sui
--    pixel logici dell'output (noctalia.outputs()). La layer editor viene
--    configurata (noctalia.layer.configure, margins) perché coincida con la
--    usable area: la toolbar NON copre più la barra Noctalia. La toolbar
--    occupa i primi TOOLBAR_H px in flow (48 px, ridotti da 56 per lasciare
--    più canvas alle zone): le zone sono disegnate nell'area restante
--    (proporzioni corrette, offset di TOOLBAR_H px rispetto alla posizione
--    reale a schermo: è una preview, le geometrie definitive sono calcolate
--    dal daemon).
--
-- 4) POSizionAMENTO ASSOLUTO: il sistema ui.* è flexbox; le zone usano
--    translateX/translateY (plugin_api 52) che compensano la posizione di
--    flow (somma delle altezze precedenti nella colonna).
--
-- INTERAZIONE STILE FANCYZONES — cosa è fattibile con le [[layer]] Noctalia
-- 5.8.0 (doc declarative-ui) e cosa no:
--   FATTIBILE (implementato):
--     * Split H/V con pulsanti dedicati + tasti s/S (il "tasto decide la
--       direzione" di FancyZones è coperto da Split H / Split V).
--     * Ridimensionamento divisore via ui.slider (drag mouse) + pulsanti −/+
--       (equivalente del "Shift+drag" di FancyZones, che le layer non hanno).
--     * Dimensione minima zona 200x200 px: clampRatioForMinSize impedisce
--       split/divisori che creerebbero metà < 200 px.
--     * Hover: il puntatore "ingrossa" la zona (border 1→2, fill più intenso)
--       via onHover — l'equivalente del "mouse che ingrossa la linea".
--     * Preview sempre visibile: dopo uno split il divisore è il confine fra
--       le due metà (border), con dimensioni live in px/% dentro ogni zona.
--   NON FATTIBILE (limiti delle layer, motivati):
--     * Click sinistro alla posizione del click per aggiungere un divisore:
--       onClick delle layer NON fornisce coordinate (solo il nodo cliccato).
--     * Click destro sul corpo di una zona: onRightClick esiste SOLO su
--       ui.button (doc: https://docs.noctalia.dev/noctalia/v5.8.0/plugins/
--       development/declarative-ui/), non su ui.column/row/box (dove stanno
--       le zone). Alternativa implementata: ogni zona ha un piccolo pulsante
--       "×" (ui.button, quindi onClick/onRightClick funzionano) che la
--       elimina con reflow. Il merge resta via pulsante "Merge" / tasto m.
--     * Alt per cambiare modalità H/V e Shift+drag: i modificatori non sono
--       tasti stampabili, quindi non arrivano al key sink (le layer non hanno
--       onKey; solo i panel con capture_keys).
--     * Preview linea che segue il mouse / drag del divisore sotto il
--       puntatore: le layer non hanno pointer-move con coordinate. Gli unici
--       nodi con coordinate sono ui.graph (controllo a grafico, non canvas
--       puntatore) e ui.pixelStream (canvas completo, ma richiede un processo
--       companion che parli il pixel-stream socket protocol: il runtime Luau
--       non espone API socket e un helper nativo è fuori scope).

local Transport = require("./transport.luau")

-- ---------------------------------------------------------------------------
-- Stato locale dell'editor
-- ---------------------------------------------------------------------------

local zones = {} -- { {id, name, x, y, w, h}, ... } in frazioni 0..1
local focusedIndex = 1
local splitPair = nil -- { aId, bId, axis = "h"|"v", boxX, boxY, boxW, boxH }
local splitRatio = 0.5
local layoutId = nil
local layoutName = noctalia.tr("editor.layout_custom")
local inputKey = 0
local zoneCounter = 0
-- TOOLBAR_H: altezza della toolbar in flow. Due righe da 48 px (totale 96):
-- una sola riga orizzontale overflowava e tagliava i controlli a destra
-- (campi W/H quasi invisibili). Ora riga 1 = struttura (titolo, split,
-- divisore, unità, info focus), riga 2 = dimensioni + azioni + key sink.
-- Tutti i controlli sono visibili a qualsiasi larghezza dello schermo.
local TOOLBAR_H = 96
-- Dimensione minima di una zona (px logici): FancyZones non permette zone
-- più piccole di 200x200. Applicata in splitFocused/moveDivider.
local MIN_ZONE_PX = 200

-- ---------------------------------------------------------------------------
-- Stringhe UI: i valori sono ora chiavi di traduzione risolte via
-- noctalia.tr() contro translations/<lang>.json (i18n nativo Noctalia).
-- ---------------------------------------------------------------------------

local STR = {
	title = noctalia.tr("editor.title"),
	unit_pct = noctalia.tr("editor.unit_pct"),
	unit_px = noctalia.tr("editor.unit_px"),
	width_ph = noctalia.tr("editor.width_placeholder"),
	height_ph = noctalia.tr("editor.height_placeholder"),
	apply = noctalia.tr("editor.apply"),
	apply_tooltip = noctalia.tr("editor.apply_tooltip"),
	unit_tooltip = noctalia.tr("editor.unit_tooltip"),
	split_h_tooltip = noctalia.tr("editor.split_h_tooltip"),
	split_v_tooltip = noctalia.tr("editor.split_v_tooltip"),
	merge_tooltip = noctalia.tr("editor.merge_tooltip"),
	delete_tooltip = noctalia.tr("editor.delete_tooltip"),
	save_tooltip = noctalia.tr("editor.save_tooltip"),
	cancel_tooltip = noctalia.tr("editor.cancel_tooltip"),
	zone_delete_tooltip = noctalia.tr("editor.zone_delete_tooltip"),
	focus_px = noctalia.tr("editor.focus_prefix"),
	px_suffix = noctalia.tr("editor.px_suffix"),
	invalid_dim = noctalia.tr("editor.invalid_dim"),
	no_usable_area = noctalia.tr("editor.no_usable_area"),
}

-- Unità di misura attiva per gli input delle dimensioni: "pct" oppure "px".
local unitMode = "pct"
-- Zona sotto il puntatore (onHover): border più spesso, stile FancyZones
-- ("il mouse ingrossa la linea di divisione"). nil = nessuna hover.
local hoveredZoneId = nil
-- Usable area dell'output di riferimento ({x,y,w,h} in px logici), ricevuta
-- dal daemon nell'evento editor.open. Serve per la conversione px↔frazione.
local usableArea = nil
-- True dopo il primo avviso di fallback (usable area non ricevuta dal
-- daemon): evita notifiche ripetute a ogni apertura dell'editor.
local warnedNoUsableArea = false
-- Testo corrente dei campi dimensione (aggiornato da onChange, usato da
-- "Applica" e da onSubmit).
local dimWText = ""
local dimHText = ""

local BUILTIN_IDS = {
	["rows-1"] = true,
	["rows-2"] = true,
	["rows-3"] = true,
	["columns-1"] = true,
	["columns-2"] = true,
	["columns-3"] = true,
	["grid-2x2"] = true,
	["grid-3x3"] = true,
	["priority-grid"] = true,
	["focus"] = true,
}

-- ---------------------------------------------------------------------------
-- Helper
-- ---------------------------------------------------------------------------

local function nextZoneId()
	zoneCounter = zoneCounter + 1
	return "z" .. zoneCounter
end

local function findZoneIndex(id)
	for i, z in ipairs(zones) do
		if z.id == id then
			return i
		end
	end
	return nil
end

-- Dimensione logica dell'output su cui questa istanza editor sta disegnando.
local function outputSize()
	local name = layer.outputName and layer.outputName() or nil
	local outputs = noctalia.outputs() or {}
	for _, o in ipairs(outputs) do
		if name == nil or o.name == name then
			return tonumber(o.width) or 1920, tonumber(o.height) or 1080
		end
	end
	return 1920, 1080
end

-- ---------------------------------------------------------------------------
-- Conversione px ↔ frazione (usa la usable area fornita dal daemon)
-- ---------------------------------------------------------------------------
--
-- Le zone sono memorizzate in frazioni 0..1 della usable area. Per mostrare
-- o impostare dimensioni in px si usa la usable area dell'output di
-- riferimento (es. 3440x1360+0+34 su DP-1):
--   px → frazione:  frazione = px / usable_area.asse
--   frazione → px:  px = frazione * usable_area.asse
-- Se il daemon non ha fornito la usable area (payload editor.open senza
-- campo), si ripiega sulla dimensione logica dell'output (noctalia.outputs)
-- con un avviso: la conversione resta coerente ma non tiene conto della barra.

local function usableW()
	if type(usableArea) == "table" and (tonumber(usableArea.w) or 0) > 0 then
		return tonumber(usableArea.w)
	end
	local ow = select(1, outputSize())
	return ow
end

local function usableH()
	if type(usableArea) == "table" and (tonumber(usableArea.h) or 0) > 0 then
		return tonumber(usableArea.h)
	end
	local _, oh = outputSize()
	return oh
end

--- px logici → frazione della usable area (asse orizzontale).
local function pxToFracW(px)
	return (tonumber(px) or 0) / usableW()
end

--- px logici → frazione della usable area (asse verticale).
local function pxToFracH(px)
	return (tonumber(px) or 0) / usableH()
end

--- Frazione della usable area → px logici (asse orizzontale).
local function fracToPxW(f)
	return (tonumber(f) or 0) * usableW()
end

--- Frazione della usable area → px logici (asse verticale).
local function fracToPxH(f)
	return (tonumber(f) or 0) * usableH()
end

--- Dimensione di una zona nell'unità attiva: px (arrotondati) oppure %
--- (una cifra decimale). Usata per i campi input e per il display.
local function zoneDimInUnit(z, which)
	-- which = "w" oppure "h"
	local frac = tonumber(which == "w" and z.w or z.h) or 0
	if unitMode == "px" then
		local px = which == "w" and fracToPxW(frac) or fracToPxH(frac)
		return tostring(math.floor(px + 0.5))
	end
	-- pct: frazione → percentuale con una cifra decimale.
	return tostring(math.floor(frac * 1000 + 0.5) / 10)
end

--- Applica un valore digitato (testo) alla dimensione di una zona,
--- convertendolo in frazione secondo l'unità attiva. Ritorna true se il
--- valore è stato applicato.
local function applyDimToZone(z, text, which)
	local n = tonumber(text)
	if not n or n <= 0 then
		return false
	end
	local frac
	if unitMode == "px" then
		frac = which == "w" and pxToFracW(n) or pxToFracH(n)
	else
		frac = n / 100
	end
	-- Clamp: la frazione deve restare 0..1 (il daemon valida x+w ≤ 1).
	frac = math.clamp(frac, 0.001, 1)
	-- Dimensione minima FancyZones (200x200 px): una zona non può scendere
	-- sotto MIN_ZONE_PX su nessun asse, nemmeno via input digitato. Se l'asse
	-- dell'area usable è più piccolo di MIN_ZONE_PX il clamp non si applica.
	local axisPx = (which == "w") and usableW() or usableH()
	if axisPx >= MIN_ZONE_PX then
		local minFrac = MIN_ZONE_PX / axisPx
		if frac < minFrac then
			frac = minFrac
		end
	end
	if which == "w" then
		z.w = frac
	else
		z.h = frac
	end
	return true
end

-- ---------------------------------------------------------------------------
-- Operazioni (tutte passano da qui: mouse e tastiera convergono su queste)
-- ---------------------------------------------------------------------------
--
-- `render` è dichiarato in forward (come in panel.luau) perché le operazioni
-- qui sotto lo chiamano dopo ogni modifica: così il display delle dimensioni
-- in px si aggiorna in tempo reale durante il drag del divisore, non solo al
-- release. La definizione effettiva è più avanti (sezione Render).

local render

local function focusZone(i)
	if i >= 1 and i <= #zones then
		focusedIndex = i
		-- Cambiando zona focus i campi dimensione vengono ricreati con i
		-- valori della nuova zona: azzera il testo memorizzato per non
		-- lasciare che "Applica" usi un valore stantio.
		dimWText = nil
		dimHText = nil
		-- Ricrea il key sink: ri-cattura il focus tastiera dopo il click.
		inputKey = inputKey + 1
		render()
	end
end

--- Clamp di un ratio di split perché entrambe le metà restino >= MIN_ZONE_PX.
--- Ritorna nil se la box è troppo piccola per essere splittata (< 2*MIN_ZONE_PX):
--- in FancyZones una zona non può scendere sotto i 200x200 px.
local function clampRatioForMinSize(boxPx, ratio)
	if (boxPx or 0) < 2 * MIN_ZONE_PX then
		return nil
	end
	local minRatio = MIN_ZONE_PX / boxPx
	return math.clamp(ratio or 0.5, minRatio, 1 - minRatio)
end

local function splitFocused(axis)
	if #zones == 0 then
		return
	end
	local z = zones[focusedIndex]
	if not z then
		return
	end
	-- Dimensione minima FancyZones: la zona deve misurare almeno 2*MIN_ZONE_PX
	-- nella direzione dello split, altrimenti le due metà sarebbero < 200 px.
	local ratio
	if axis == "h" then
		ratio = clampRatioForMinSize(fracToPxW(z.w), splitRatio)
	else
		ratio = clampRatioForMinSize(fracToPxH(z.h), splitRatio)
	end
	if not ratio then
		noctalia.notify("Umbriel FancyZones", noctalia.tr("editor.zone_too_small", { min = tostring(MIN_ZONE_PX) }))
		return
	end
	local a, b
	if axis == "h" then
		a = { id = nextZoneId(), name = z.name, x = z.x, y = z.y, w = z.w * ratio, h = z.h }
		b = { id = nextZoneId(), name = z.name, x = z.x + z.w * ratio, y = z.y, w = z.w * (1 - ratio), h = z.h }
	else
		a = { id = nextZoneId(), name = z.name, x = z.x, y = z.y, w = z.w, h = z.h * ratio }
		b = { id = nextZoneId(), name = z.name, x = z.x, y = z.y + z.h * ratio, w = z.w, h = z.h * (1 - ratio) }
	end
	-- Sostituisci la zona focus con le due nuove.
	table.remove(zones, focusedIndex)
	table.insert(zones, focusedIndex, b)
	table.insert(zones, focusedIndex, a)
	splitPair = {
		aId = a.id,
		bId = b.id,
		axis = axis,
		boxX = z.x,
		boxY = z.y,
		boxW = z.w,
		boxH = z.h,
	}
	splitRatio = ratio
	focusedIndex = focusedIndex -- la zona A è ora in focusedIndex
	inputKey = inputKey + 1
	render()
end

local function moveDivider(delta)
	if not splitPair then
		return
	end
	-- Clamp del divisore: oltre al margine 0.05..0.95, nessuna metà deve
	-- scendere sotto MIN_ZONE_PX (FancyZones min 200x200).
	local boxPx = splitPair.axis == "h" and fracToPxW(splitPair.boxW) or fracToPxH(splitPair.boxH)
	local lo, hi = 0.05, 0.95
	if (boxPx or 0) >= 2 * MIN_ZONE_PX then
		local minRatio = MIN_ZONE_PX / boxPx
		lo = math.max(lo, minRatio)
		hi = math.min(hi, 1 - minRatio)
	end
	splitRatio = math.clamp(splitRatio + delta, lo, hi)
	local ai = findZoneIndex(splitPair.aId)
	local bi = findZoneIndex(splitPair.bId)
	if not ai or not bi then
		return
	end
	local a, b = zones[ai], zones[bi]
	if splitPair.axis == "h" then
		a.w = splitPair.boxW * splitRatio
		b.w = splitPair.boxW * (1 - splitRatio)
		b.x = splitPair.boxX + a.w
	else
		a.h = splitPair.boxH * splitRatio
		b.h = splitPair.boxH * (1 - splitRatio)
		b.y = splitPair.boxY + a.h
	end
	inputKey = inputKey + 1
	render()
end

local function mergeFocused()
	if not splitPair then
		noctalia.notify("Umbriel FancyZones", noctalia.tr("editor.no_split_pair"))
		return
	end
	local ai = findZoneIndex(splitPair.aId)
	local bi = findZoneIndex(splitPair.bId)
	if not ai or not bi then
		splitPair = nil
		return
	end
	-- Unione = bounding box della coppia (il daemon lo tratta come bbox).
	local a, b = zones[ai], zones[bi]
	local minX = math.min(a.x, b.x)
	local minY = math.min(a.y, b.y)
	local maxX = math.max(a.x + a.w, b.x + b.w)
	local maxY = math.max(a.y + a.h, b.y + b.h)
	local keepIndex = math.min(ai, bi)
	local removeIndex = math.max(ai, bi)
	zones[keepIndex] = { id = a.id, name = a.name, x = minX, y = minY, w = maxX - minX, h = maxY - minY }
	table.remove(zones, removeIndex)
	splitPair = nil
	focusedIndex = math.min(focusedIndex, #zones)
	inputKey = inputKey + 1
	render()
end

--- Reflow dopo una cancellazione: le zone rimanenti vengono ri-tesellate a
--- griglia (rows = ceil(sqrt(n)), ogni riga tesa su tutta la larghezza) così
--- non resta mai un'area senza zone (niente "buchi" dopo un delete).
local function reflowZones()
	local n = #zones
	if n == 0 then
		return
	end
	-- Griglia: con 1-2 zone una sola riga (affiancate, come si aspetta dopo
	-- la cancellazione di una zona centrale); altrimenti rows = ceil(sqrt(n)).
	local rows
	if n <= 2 then
		rows = 1
	else
		rows = math.ceil(math.sqrt(n))
	end
	local cols = math.ceil(n / rows)
	local idx = 1
	for r = 0, rows - 1 do
		local inRow = math.min(cols, n - r * cols)
		if inRow > 0 then
			local y = r / rows
			local h = 1 / rows
			for c = 0, inRow - 1 do
				local z = zones[idx]
				if z then
					z.x = c / inRow
					z.y = y
					z.w = 1 / inRow
					z.h = h
				end
				idx = idx + 1
			end
		end
	end
end

--- Elimina la zona all'indice i (1-based) e ricompone le rimanenti (reflow).
--- Usata sia dal pulsante Delete/tasto d (deleteFocused) sia dal pulsante "×"
--- dentro ogni zona (click mouse diretto).
local function deleteZoneAt(i)
	if #zones <= 1 then
		noctalia.notify("Umbriel FancyZones", noctalia.tr("editor.cannot_delete_last_zone"))
		return
	end
	if i < 1 or i > #zones then
		return
	end
	table.remove(zones, i)
	-- Il reflow cambia la geometria di tutte le zone: una coppia di split
	-- non ha più senso (il divisore non corrisponde più a nessun confine).
	splitPair = nil
	reflowZones()
	if focusedIndex > #zones then
		focusedIndex = #zones
	end
	inputKey = inputKey + 1
	render()
end

local function deleteFocused()
	deleteZoneAt(focusedIndex)
end

--- Applica alle dimensioni della zona focus i testi digitati nei campi
--- (dimWText/dimHText), convertendoli in frazione secondo l'unità attiva.
--- Chiamata dal pulsante "Applica" e dall'Invio (onSubmit) nei campi.
local function applyStoredDims()
	local z = zones[focusedIndex]
	if not z then
		return
	end
	local changed = false
	if dimWText ~= nil and dimWText ~= "" then
		if applyDimToZone(z, dimWText, "w") then
			changed = true
		else
			noctalia.notify("Umbriel FancyZones", noctalia.tr("editor.invalid_dim_width", { value = tostring(dimWText) }))
		end
	end
	if dimHText ~= nil and dimHText ~= "" then
		if applyDimToZone(z, dimHText, "h") then
			changed = true
		else
			noctalia.notify("Umbriel FancyZones", noctalia.tr("editor.invalid_dim_height", { value = tostring(dimHText) }))
		end
	end
	if changed then
		-- Azzera i testi memorizzati: i campi vengono ricreati (key nuova)
		-- con i valori aggiornati della zona.
		dimWText = nil
		dimHText = nil
		inputKey = inputKey + 1
		render()
	end
end

local function buildLayout()
	-- Editing su layout built-in → sempre un layout custom nuovo (id riservato
	-- non riutilizzabile): suffisso "-custom".
	local baseId = layoutId or "canvas-custom"
	local id
	if BUILTIN_IDS[baseId] then
		id = baseId .. "-custom"
	else
		id = baseId
	end
	local outZones = {}
	for i, z in ipairs(zones) do
		table.insert(outZones, {
			id = z.id,
			name = z.name or noctalia.tr("editor.zone_name", { index = i }),
			unit = "fraction",
			x = z.x,
			y = z.y,
			w = z.w,
			h = z.h,
		})
	end
	return {
		id = id,
		name = layoutName,
		type = "canvas",
		zones = outZones,
		spacing = { around = 8, between = 8 },
		source = "custom",
	}
end

local function save()
	local layout = buildLayout()
	local ok = Transport.request("editor.save", { layout = layout }, function(resp)
		if resp and resp.err then
			noctalia.notifyError("Umbriel FancyZones", noctalia.tr("editor.save_rejected", { error = tostring(resp.err) }))
		end
		-- In caso di successo il daemon pusha editor.closed → il bridge nasconde.
	end)
	if not ok then
		noctalia.notifyError("Umbriel FancyZones", noctalia.tr("editor.mailbox_write_failed"))
	end
end

local function cancel()
	Transport.request("editor.cancel", {})
	-- Il daemon pusha editor.closed → il bridge nasconde la layer.
end

-- ---------------------------------------------------------------------------
-- Key sink (tastiera): l'input viene ricreato a ogni tasto (key nuova) così
-- non accumula testo e ri-cattura il focus.
-- ---------------------------------------------------------------------------

local function onKeyChar(text)
	if type(text) ~= "string" or text == "" then
		return
	end
	-- Esc difensivo: se il runtime consegna ESC come carattere (\27), esce
	-- dall'editor come il pulsante Cancel. (Nota: su Noctalia 5.8.0 le layer
	-- non hanno onKey globale e il key sink riceve solo tasti stampabili,
	-- quindi nella pratica Esc può non arrivare mai: vedi header.)
	if text:find("\27", 1, true) then
		cancel()
		return
	end
	local ch = text:sub(-1)
	if ch == "s" then
		splitFocused("h")
	elseif ch == "S" then
		splitFocused("v")
	elseif ch == "d" then
		deleteFocused()
	elseif ch == "m" then
		mergeFocused()
	else
		inputKey = inputKey + 1
		return
	end
	inputKey = inputKey + 1
end

-- ---------------------------------------------------------------------------
-- Render
-- ---------------------------------------------------------------------------

render = function()
	-- Canvas di mappatura: la usable area se la layer le coincide (margins
	-- applicati da applyUsableAreaMargins), altrimenti l'output logico.
	-- usableW/usableH implementano già questo fallback.
	local ow, oh = usableW(), usableH()
	local areaH = oh - TOOLBAR_H

	-- Toolbar (primo figlio in flow: occupa i primi TOOLBAR_H px).
	local focused = zones[focusedIndex]
	local focusedLabel = focused and (tostring(focused.name or focused.id) .. " (" .. tostring(focusedIndex) .. "/" .. tostring(#zones) .. ")") or "—"
	-- Dimensione della zona focus nell'unità attiva, per il display in px.
	local focusedPx = focused and (zoneDimInUnit(focused, "w") .. "×" .. zoneDimInUnit(focused, "h") .. (unitMode == "px" and STR.px_suffix or "%")) or "—"

	-- Toolbar: DUE righe (una sola riga overflowava e tagliava i controlli a
	-- destra). Riga 1 = struttura: titolo, split, divisore, unità, info focus.
	local toolbarRow1 = ui.row({
		height = 48,
		align = "center",
		gap = 6,
		padding = 8,
		fill = "surface_container/0.95",
	}, {
		ui.label({ text = STR.title, fontWeight = "bold", color = "primary" }),
		ui.button({ text = noctalia.tr("editor.split_h"), controlSize = "sm", tooltip = STR.split_h_tooltip, onClick = function() splitFocused("h") end }),
		ui.button({ text = noctalia.tr("editor.split_v"), controlSize = "sm", tooltip = STR.split_v_tooltip, onClick = function() splitFocused("v") end }),
		ui.button({ text = "−", controlSize = "sm", tooltip = noctalia.tr("editor.divider_left_tooltip"), onClick = function() moveDivider(-0.02) end }),
		ui.button({ text = "+", controlSize = "sm", tooltip = noctalia.tr("editor.divider_right_tooltip"), onClick = function() moveDivider(0.02) end }),
		ui.slider({
			min = 0.05,
			max = 0.95,
			step = 0.01,
			value = splitRatio,
			enabled = splitPair ~= nil,
			controlSize = "sm",
			width = 120,
			onChange = function(v) moveDivider((tonumber(v) or 0.5) - splitRatio) end,
		}),
		-- Toggle unità di misura per le dimensioni della zona focus.
		-- BUGFIX: selectedIndex è 0-BASED (verificato nel repo ufficiale:
		-- `aspectRatioIndex = 0` = prima opzione, accesso `options[idx + 1]`).
		-- Prima era `(unitMode == "px") and 2 or 1`: con unitMode="pct"
		-- passava 1 → selezionava "px" (seconda opzione) mentre i valori erano
		-- in %. Ora: 0 = "%", 1 = "px", coerente con unitMode.
		ui.segmented({
			options = { STR.unit_pct, STR.unit_px },
			selectedIndex = (unitMode == "px") and 1 or 0,
			height = 32,
			tooltip = STR.unit_tooltip,
			onChange = function(index, value)
				-- Firma: (indice, valore), entrambi stringhe. L'indice è la
				-- fonte primaria (0 = "%", 1 = "px"); il valore è un fallback
				-- difensivo nel caso la firma cambi.
				local idx = tonumber(index)
				if idx ~= nil then
					unitMode = (idx >= 1) and "px" or "pct"
				else
					unitMode = (value == STR.unit_px) and "px" or "pct"
				end
				-- Ricrea i campi dimensione con i valori nella nuova unità.
				dimWText = nil
				dimHText = nil
				inputKey = inputKey + 1
				render()
			end,
		}),
		ui.label({ text = STR.focus_px .. focusedLabel .. " · " .. focusedPx, color = "on_surface_variant" }),
	})
	-- Riga 2: campi dimensione + azioni + key sink.
	local toolbarRow2 = ui.row({
		height = 48,
		align = "center",
		gap = 6,
		padding = 8,
		fill = "surface_container/0.9",
	}, {
		-- Campi dimensione (Larghezza × Altezza) della zona focus, nell'unità
		-- attiva. value = testo iniziale: i campi vengono ricreati (key legata
		-- a inputKey+unità) così mostrano i valori aggiornati della zona.
		-- BUGFIX toolbar destra: etichetta "×" esplicita fra i due campi +
		-- controlSize="sm" così niente viene tagliato e si legge subito che
		-- sono Larghezza × Altezza.
		ui.label({ text = "W", color = "on_surface_variant", fontSize = 12 }),
		ui.input({
			key = "dimw-" .. inputKey .. "-" .. unitMode,
			value = focused and zoneDimInUnit(focused, "w") or "",
			placeholder = STR.width_ph,
			width = 84,
			controlSize = "sm",
			submitOnEnter = true,
			onChange = function(text) dimWText = text end,
			onSubmit = function(text)
				dimWText = text
				applyStoredDims()
			end,
		}),
		ui.label({ text = "×", color = "on_surface_variant", fontSize = 12 }),
		ui.input({
			key = "dimh-" .. inputKey .. "-" .. unitMode,
			value = focused and zoneDimInUnit(focused, "h") or "",
			placeholder = STR.height_ph,
			width = 84,
			controlSize = "sm",
			submitOnEnter = true,
			onChange = function(text) dimHText = text end,
			onSubmit = function(text)
				dimHText = text
				applyStoredDims()
			end,
		}),
		ui.button({ text = STR.apply, controlSize = "sm", tooltip = STR.apply_tooltip, onClick = function() applyStoredDims() end }),
		ui.button({ text = noctalia.tr("editor.merge"), controlSize = "sm", tooltip = STR.merge_tooltip, onClick = function() mergeFocused() end }),
		ui.button({ text = noctalia.tr("editor.delete"), controlSize = "sm", variant = "destructive", tooltip = STR.delete_tooltip, onClick = function() deleteFocused() end }),
		ui.button({ text = noctalia.tr("editor.save"), controlSize = "sm", variant = "primary", tooltip = STR.save_tooltip, onClick = function() save() end }),
		ui.button({ text = noctalia.tr("editor.cancel"), controlSize = "sm", variant = "ghost", tooltip = STR.cancel_tooltip, onClick = function() cancel() end }),
		-- Key sink: input focusato, frame nascosto, ricreato a ogni tasto.
		ui.input({
			key = "keysink-" .. inputKey,
			focus = true,
			frameVisible = false,
			width = 40,
			placeholder = "s/S/d/m",
			onChange = function(text) onKeyChar(text) end,
		}),
	})
	local toolbar = ui.column({ height = TOOLBAR_H, gap = 0 }, { toolbarRow1, toolbarRow2 })

	-- Zone: ogni zona è un ui.column con size esplicita e translate che
	-- compensa la posizione di flow dentro l'area sotto la toolbar.
	local zoneChildren = {}
	local flowY = 0
	for i, z in ipairs(zones) do
		local zx = (tonumber(z.x) or 0) * ow
		local zy = (tonumber(z.y) or 0) * areaH
		local zw = (tonumber(z.w) or 0) * ow
		local zh = (tonumber(z.h) or 0) * areaH
		if zw > 0 and zh > 0 then
			local isFocused = (i == focusedIndex)
			local isHovered = (hoveredZoneId == tostring(z.id or i))
			local primary = noctalia.getColor("primary") or "#4f9dde"
			-- fill: zona focus più intensa (alpha 0.45), hover 0.30, altre 0.18
			local alpha = isFocused and 0.45 or (isHovered and 0.30 or 0.18)
			local a = math.clamp(math.floor(alpha * 255 + 0.5), 0, 255)
			local fillHex = (type(primary) == "string" and #primary >= 7) and (primary .. string.format("%02x", a)) or "#4f9dde"
			-- border: focus=3, hover=2 (FancyZones "il mouse ingrossa la linea"), altre=1
			local bw = isFocused and 3 or (isHovered and 2 or 1)
			local box = ui.column({
				key = "zone-" .. tostring(z.id or i),
				width = zw,
				height = zh,
				translateX = zx,
				translateY = zy - flowY,
				fill = fillHex,
				border = primary,
				borderWidth = bw,
				align = "center",
				justify = "center",
				onClick = function() focusZone(i) end,
				-- Hover FancyZones: il puntatore "ingrossa" la zona/bordo.
				-- Guard: render() solo allo stato change (no loop; il nodo ha
				-- key stabile, Noctalia lo aggiorna in-place senza distruggerlo).
				onHover = function(state)
					local id = tostring(z.id or i)
					local newHover = (state == "true") and id or nil
					if hoveredZoneId ~= newHover then
						hoveredZoneId = newHover
						render()
					end
				end,
			}, {
				ui.label({
					text = tostring(z.name or z.id or ""),
					color = "on_surface",
					fontWeight = isFocused and "bold" or "normal",
				}),
				-- Display in tempo reale delle dimensioni in px della zona:
				-- ricalcolato a ogni render (ogni drag del divisore o modifica
				-- passa da render()), quindi si aggiorna mentre si trascina.
				ui.label({
					text = zoneDimInUnit(z, "w") .. "×" .. zoneDimInUnit(z, "h") .. (unitMode == "px" and STR.px_suffix or "%"),
					color = "on_surface_variant",
					fontSize = 12,
				}),
				-- Delete col mouse: ui.button è l'unico controllo con onClick
				-- affidabile e gestisce anche il right-click (onRightClick),
				-- che le zone come ui.column non hanno (doc declarative-ui:
				-- onRightClick esiste solo su ui.button). Il pulsante "×"
				-- elimina questa zona con reflow (niente buchi).
				ui.button({
					text = "×",
					controlSize = "sm",
					variant = "ghost",
					tooltip = STR.zone_delete_tooltip,
					onClick = function() deleteZoneAt(i) end,
				}),
			})
			table.insert(zoneChildren, box)
		end
		flowY = flowY + zh
	end

	local zonesContainer = ui.column({ flexGrow = 1, align = "start" }, zoneChildren)
	layer.render(ui.column({ align = "start" }, { toolbar, zonesContainer }))
end

-- ---------------------------------------------------------------------------
-- Lifecycle
-- ---------------------------------------------------------------------------

-- Forward: definita sotto (serve anche al fallback status, che gira dopo).
local applyUsableAreaMargins

--- Fallback: se il payload editor.open non contiene usableArea, la
--- richiediamo con `status` (che la espone in outputs[].usableArea) e la
--- memorizziamo. Non bloccante: nel frattempo usableW/usableH ripiegano
--- sulla dimensione logica dell'output. Al primo fallimento avvisiamo
--- l'utente (una sola volta per sessione dell'entry).
local function notifyNoUsableArea()
	if not warnedNoUsableArea then
		warnedNoUsableArea = true
		noctalia.notify("Umbriel FancyZones", STR.no_usable_area)
	end
end

local function requestUsableAreaFromStatus()
	Transport.request("status", { json = true }, function(resp)
		local ok = type(resp) == "table" and resp.ok or nil
		if type(ok) ~= "table" or type(ok.outputs) ~= "table" then
			notifyNoUsableArea()
			return
		end
		-- Output di riferimento: quello focusato, altrimenti il primo.
		local target
		for _, o in ipairs(ok.outputs) do
			if o.focused then
				target = o
				break
			end
		end
		target = target or ok.outputs[1]
		local ua = type(target) == "table" and target.usableArea or nil
		if type(ua) == "table" and (tonumber(ua.w) or 0) > 0 and (tonumber(ua.h) or 0) > 0 then
			usableArea = {
				x = tonumber(ua.x) or 0,
				y = tonumber(ua.y) or 0,
				w = tonumber(ua.w),
				h = tonumber(ua.h),
			}
			applyUsableAreaMargins(usableArea)
			render()
		else
			notifyNoUsableArea()
		end
	end)
end

--- BUGFIX "area superiore inutilizzabile": la layer editor è full-screen e la
--- toolbar in cima copriva la barra Noctalia (usable area 3440x1360+0+34 →
--- barra 34 px) più una fascia di canvas. Configuriamo la layer perché
--- coincida con la usable area (margins = inset rispetto ai bordi
--- dell'output, plugin_api 36): la toolbar resta SOTTO la barra, le zone
--- partono sotto la toolbar e il preview è mappato sulla usable area reale.
--- Se il payload non contiene usableArea non tocchiamo i margins
--- (comportamento precedente, full-screen).
applyUsableAreaMargins = function(ua)
	if type(ua) ~= "table" then
		return
	end
	local ow, oh = outputSize()
	local ux = tonumber(ua.x) or 0
	local uy = tonumber(ua.y) or 0
	local uw = tonumber(ua.w) or ow
	local uh = tonumber(ua.h) or oh
	noctalia.layer.configure("editor", {
		margins = {
			top = math.max(0, uy),
			bottom = math.max(0, oh - (uy + uh)),
			left = math.max(0, ux),
			right = math.max(0, ow - (ux + uw)),
		},
	})
end

local function openEditor(payload)
	layoutId = payload.layoutId
	layoutName = payload.layoutName or noctalia.tr("editor.layout_custom_of", { id = tostring(payload.layoutId or "canvas") })
	zones = {}
	zoneCounter = 0
	splitPair = nil
	splitRatio = 0.5
	focusedIndex = 1
	-- Usable area per la conversione px↔frazione: il daemon la include nel
	-- payload editor.open (campo usableArea). Se assente (daemon vecchio),
	-- la richiediamo con `status` e la ripieghiamo sulla dimensione logica
	-- dell'output (vedi usableW/usableH).
	if type(payload.usableArea) == "table" then
		usableArea = {
			x = tonumber(payload.usableArea.x) or 0,
			y = tonumber(payload.usableArea.y) or 0,
			w = tonumber(payload.usableArea.w) or 0,
			h = tonumber(payload.usableArea.h) or 0,
		}
		applyUsableAreaMargins(usableArea)
	else
		usableArea = nil
		requestUsableAreaFromStatus()
	end
	if type(payload.zones) == "table" and #payload.zones > 0 then
		for i, z in ipairs(payload.zones) do
			table.insert(zones, {
				id = tostring(z.id or nextZoneId()),
				name = z.name,
				x = tonumber(z.x) or 0,
				y = tonumber(z.y) or 0,
				w = tonumber(z.w) or 1,
				h = tonumber(z.h) or 1,
			})
		end
	else
		-- Partenza da una zona full-screen.
		table.insert(zones, { id = nextZoneId(), name = noctalia.tr("editor.zone_name", { index = 1 }), x = 0, y = 0, w = 1, h = 1 })
	end
	inputKey = inputKey + 1
	render()
end

do
	local initial = noctalia.state.get("editor.open")
	if type(initial) == "table" then
		openEditor(initial)
	end
end

noctalia.state.watch("editor.open", function(payload)
	if type(payload) == "table" then
		openEditor(payload)
	end
end)

-- Il transport dell'editor polla le risposte (es. editor.save).
Transport.start(100)
function update()
	Transport.onUpdate()
end

noctalia.log("editor: entry caricata (lazy, in attesa di editor.open)")
