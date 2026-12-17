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
-- 1) TASTIERA: le [[layer]] di Noctalia 5.8.0 NON ricevono onKey (solo i
--    [[panel]] con capture_keys). Workaround: un ui.input "key sink" nella
--    toolbar, focusato, cattura i tasti stampabili:
--      s    → split orizzontale (zona focus in due, sinistra/destra)
--      S    → split verticale   (zona focus in due, alto/basso; Shift+s)
--      d    → elimina la zona focus
--      m    → unisce la zona focus col suo sibling di split
--    Ad ogni tasto l'input viene ricreato vuoto (key nuova) così non accumula
--    testo e ri-cattura il focus; i click sulle zone ricreato l'input per
--    non perdere il focus tastiera.
--
-- 2) FRECCE: i tasti freccia non sono stampabili, quindi non arrivano al key
--    sink. Il drag del divisore è disponibile via ui.slider (mouse) e via
--    pulsanti −/+ nella toolbar. Un eventuale supporto frecce reale richiederebbe
--    un'entry [[panel]] con capture_keys, escluso dai contratti congelati.
--
-- 3) PREVIEW: le zone sono disegnate in frazioni della usable area mappate sui
--    pixel logici dell'output (noctalia.outputs()). La toolbar occupa i primi
--    56 px in flow: le zone sono disegnate nell'area restante (proporzioni
--    corrette, offset di 56 px rispetto alla posizione reale a schermo: è una
--    preview, le geometrie definitive sono calcolate dal daemon).
--
-- 4) POSizionAMENTO ASSOLUTO: il sistema ui.* è flexbox; le zone usano
--    translateX/translateY (plugin_api 52) che compensano la posizione di
--    flow (somma delle altezze precedenti nella colonna).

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
local TOOLBAR_H = 56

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
	focus_px = noctalia.tr("editor.focus_prefix"),
	px_suffix = noctalia.tr("editor.px_suffix"),
	invalid_dim = noctalia.tr("editor.invalid_dim"),
	no_usable_area = noctalia.tr("editor.no_usable_area"),
}

-- Unità di misura attiva per gli input delle dimensioni: "pct" oppure "px".
local unitMode = "pct"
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

local function splitFocused(axis)
	if #zones == 0 then
		return
	end
	local z = zones[focusedIndex]
	if not z then
		return
	end
	local ratio = splitRatio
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
	splitRatio = math.clamp(splitRatio + delta, 0.05, 0.95)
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

local function deleteFocused()
	if #zones <= 1 then
		noctalia.notify("Umbriel FancyZones", noctalia.tr("editor.cannot_delete_last_zone"))
		return
	end
	table.remove(zones, focusedIndex)
	if splitPair then
		local ai = findZoneIndex(splitPair.aId)
		local bi = findZoneIndex(splitPair.bId)
		if not ai or not bi then
			splitPair = nil
		end
	end
	focusedIndex = math.min(focusedIndex, #zones)
	inputKey = inputKey + 1
	render()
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
	local ow, oh = outputSize()
	local areaH = oh - TOOLBAR_H

	-- Toolbar (primo figlio in flow: occupa i primi TOOLBAR_H px).
	local focused = zones[focusedIndex]
	local focusedLabel = focused and (tostring(focused.name or focused.id) .. " (" .. tostring(focusedIndex) .. "/" .. tostring(#zones) .. ")") or "—"
	-- Dimensione della zona focus nell'unità attiva, per il display in px.
	local focusedPx = focused and (zoneDimInUnit(focused, "w") .. "×" .. zoneDimInUnit(focused, "h") .. (unitMode == "px" and STR.px_suffix or "%")) or "—"

	local toolbar = ui.row({
		height = TOOLBAR_H,
		align = "center",
		gap = 8,
		padding = 8,
		fill = "surface_container/0.95",
	}, {
		ui.label({ text = STR.title, fontWeight = "bold", color = "primary" }),
		ui.button({ text = noctalia.tr("editor.split_h"), onClick = function() splitFocused("h") end }),
		ui.button({ text = noctalia.tr("editor.split_v"), onClick = function() splitFocused("v") end }),
		ui.button({ text = "−", tooltip = noctalia.tr("editor.divider_left_tooltip"), onClick = function() moveDivider(-0.02) end }),
		ui.button({ text = "+", tooltip = noctalia.tr("editor.divider_right_tooltip"), onClick = function() moveDivider(0.02) end }),
		ui.slider({
			min = 0.05,
			max = 0.95,
			step = 0.01,
			value = splitRatio,
			enabled = splitPair ~= nil,
			width = 160,
			onChange = function(v) moveDivider((tonumber(v) or 0.5) - splitRatio) end,
		}),
		-- Toggle unità di misura per le dimensioni della zona focus.
		ui.segmented({
			options = { STR.unit_pct, STR.unit_px },
			selectedIndex = (unitMode == "px") and 2 or 1,
			tooltip = STR.unit_tooltip,
			onChange = function(a, b)
				-- Firma: (indice, valore) oppure (valore); difensivo come in
				-- panel.luau. Il valore è l'etichetta dell'opzione scelta.
				local value = b
				if type(value) ~= "string" and type(a) == "string" then
					value = a
				end
				unitMode = (value == STR.unit_px) and "px" or "pct"
				-- Ricrea i campi dimensione con i valori nella nuova unità.
				dimWText = nil
				dimHText = nil
				inputKey = inputKey + 1
				render()
			end,
		}),
		-- Campi dimensione (Larghezza × Altezza) della zona focus, nell'unità
		-- attiva. value = testo iniziale: i campi vengono ricreati (key legata
		-- a inputKey+unità) così mostrano i valori aggiornati della zona.
		ui.input({
			key = "dimw-" .. inputKey .. "-" .. unitMode,
			value = focused and zoneDimInUnit(focused, "w") or "",
			placeholder = STR.width_ph,
			width = 90,
			submitOnEnter = true,
			onChange = function(text) dimWText = text end,
			onSubmit = function(text)
				dimWText = text
				applyStoredDims()
			end,
		}),
		ui.input({
			key = "dimh-" .. inputKey .. "-" .. unitMode,
			value = focused and zoneDimInUnit(focused, "h") or "",
			placeholder = STR.height_ph,
			width = 90,
			submitOnEnter = true,
			onChange = function(text) dimHText = text end,
			onSubmit = function(text)
				dimHText = text
				applyStoredDims()
			end,
		}),
		ui.button({ text = STR.apply, tooltip = STR.apply_tooltip, onClick = function() applyStoredDims() end }),
		ui.button({ text = noctalia.tr("editor.merge"), onClick = function() mergeFocused() end }),
		ui.button({ text = noctalia.tr("editor.delete"), variant = "destructive", onClick = function() deleteFocused() end }),
		ui.button({ text = noctalia.tr("editor.save"), variant = "primary", onClick = function() save() end }),
		ui.button({ text = noctalia.tr("editor.cancel"), variant = "ghost", onClick = function() cancel() end }),
		ui.label({ text = STR.focus_px .. focusedLabel .. " · " .. focusedPx, color = "on_surface_variant" }),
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
			local primary = noctalia.getColor("primary") or "#4f9dde"
			-- fill: zona focus più intensa (alpha 0.45), altre 0.18
			local alpha = isFocused and 0.45 or 0.18
			local a = math.clamp(math.floor(alpha * 255 + 0.5), 0, 255)
			local fillHex = (type(primary) == "string" and #primary >= 7) and (primary .. string.format("%02x", a)) or "#4f9dde"
			local box = ui.column({
				key = "zone-" .. tostring(z.id or i),
				width = zw,
				height = zh,
				translateX = zx,
				translateY = zy - flowY,
				fill = fillHex,
				border = primary,
				borderWidth = isFocused and 3 or 1,
				align = "center",
				justify = "center",
				onClick = function() focusZone(i) end,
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
			render()
		else
			notifyNoUsableArea()
		end
	end)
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
