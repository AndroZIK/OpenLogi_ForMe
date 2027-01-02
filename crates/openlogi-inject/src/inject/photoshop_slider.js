// Runs inside Photoshop, whose ExtendScript is ECMAScript 3 with Adobe's own
// objects. It reads one value of the selected layer, changes it by some steps,
// and answers "value|memo", the value in hundredths, or "" when there is nothing
// to change. The memo is handed back with the next call.
//
// An adjustment goes into an adjustment layer above the selected layer, so the
// picture itself stays as it is. A layer of that kind already there is used.
(function (job) {
    function id(name) {
        return stringIDToTypeID(name);
    }

    var KINDS = {
        exposure: { exposure: 0, offset: 0, gammaCorrection: 1 },
        brightnessEvent: { brightness: 0, center: 0 },
        vibrance: { vibrance: 0, saturation: 0, temperature: 0, tint: 0 },
        hueSaturation: { hue: 0, saturation: 0, lightness: 0 },
        colorBalance: { 0: 0, 1: 0, 2: 0 },
        clarity: { clarity: 0, dehaze: 0 },
        grainAdjustment: { grainAmount: 0 },
        light: { highlights: 0, shadows: 0, whites: 0, blacks: 0 }
    };

    // These are made with Photoshop's own settings first and changed then, since
    // they have settings that are not known here.
    var MADE_AS_THEY_ARE = { clarity: true, grainAdjustment: true, light: true };

    // The class a kind has in Photoshop. Light is a mode of Brightness/Contrast.
    function classOf(kind) {
        return id(kind === "light" ? "brightnessEvent" : kind);
    }

    function layerAt(put) {
        var reference = new ActionReference();
        put(reference);
        return describe(executeActionGet(reference));
    }

    function describe(descriptor) {
        var layer = {
            id: descriptor.getInteger(id("layerID")),
            index: descriptor.getInteger(id("itemIndex")),
            clipped: flag(descriptor, "group"),
            background: flag(descriptor, "background"),
            kind: null,
            settings: null
        };
        var key = id("adjustment");
        if (descriptor.hasKey(key)) {
            var list = descriptor.getList(key);
            if (list.count > 0) {
                layer.kind = typeIDToStringID(list.getObjectType(0));
                layer.settings = list.getObjectValue(0);
                if (layer.kind === "brightnessEvent" && isLight(layer.settings)) {
                    layer.kind = "light";
                }
            }
        }
        return layer;
    }

    function isLight(settings) {
        var key = id("brightnessMode");
        return (
            settings.hasKey(key) &&
            settings.getEnumerationValue(key) === id("brightnessModeLight")
        );
    }

    function flag(descriptor, name) {
        return descriptor.hasKey(id(name)) && descriptor.getBoolean(id(name));
    }

    function selectedLayer() {
        return layerAt(function (reference) {
            reference.putEnumerated(id("layer"), id("ordinal"), id("targetEnum"));
        });
    }

    function layerAtIndex(index) {
        try {
            return layerAt(function (reference) {
                reference.putIndex(id("layer"), index);
            });
        } catch (beyondTheLastLayer) {
            return null;
        }
    }

    // Whether a layer counts from 0 or 1 depends on the document's background.
    function indexOf(layer) {
        for (var index = layer.index; index >= layer.index - 1; index--) {
            var found = layerAtIndex(index);
            if (found && found.id === layer.id) {
                return index;
            }
        }
        return null;
    }

    // The adjustment layer of this kind that belongs to the selected layer: itself,
    // or one of the adjustment layers stacked with it.
    function findTarget(selected, clipped) {
        if (selected.kind === job.kind) {
            return selected;
        }
        var start = indexOf(selected);
        if (start === null) {
            return null;
        }
        var directions = selected.kind ? [1, -1] : [1];
        for (var i = 0; i < directions.length; i++) {
            var index = start + directions[i];
            var layer = layerAtIndex(index);
            while (layer && layer.kind && layer.clipped === clipped) {
                if (layer.kind === job.kind) {
                    return layer;
                }
                index += directions[i];
                layer = layerAtIndex(index);
            }
        }
        return null;
    }

    function number(descriptor, name) {
        var key = id(name);
        if (!descriptor || !descriptor.hasKey(key)) {
            key = job.kind === "light" && descriptor ? keyLike(descriptor, name) : null;
        }
        if (key === null) {
            return null;
        }
        return descriptor.getType(key) === DescValueType.DOUBLETYPE
            ? descriptor.getDouble(key)
            : descriptor.getInteger(key);
    }

    // What Photoshop calls the settings of a Light layer is not documented, so the
    // layer is asked for the one that begins like "highlight".
    function keyLike(settings, name) {
        var start = name.substring(0, name.length - 1);
        for (var i = 0; i < settings.count; i++) {
            var key = settings.getKey(i);
            if (typeIDToStringID(key).toLowerCase().indexOf(start) === 0) {
                return key;
            }
        }
        return null;
    }

    // Photoshop leaves brightness and contrast out of the layer's description
    // unless they are legacy ones. Its export description has them.
    function exported(layer) {
        try {
            var reference = new ActionReference();
            reference.putProperty(id("property"), id("json"));
            reference.putEnumerated(id("document"), id("ordinal"), id("targetEnum"));
            var request = new ActionDescriptor();
            request.putReference(id("null"), reference);
            request.putInteger(id("layerID"), layer.id);
            request.putBoolean(id("layerInfo"), true);
            request.putBoolean(id("includeAncestors"), false);
            return executeAction(id("get"), request, DialogModes.NO).getString(id("json"));
        } catch (noExport) {
            return "";
        }
    }

    // Changes to a single range of colors stand in the same list.
    function masterIndex(channels) {
        for (var i = 0; i < channels.count; i++) {
            if (!channels.getObjectValue(i).hasKey(id("localRange"))) {
                return i;
            }
        }
        return null;
    }

    function readValues(layer, memo) {
        var values = {};
        var known = false;
        var settings = layer.settings;
        var name;
        if (job.kind === "hueSaturation" && settings.hasKey(id("adjustment"))) {
            var channels = settings.getList(id("adjustment"));
            var master = masterIndex(channels);
            settings = master === null ? null : channels.getObjectValue(master);
        }
        var midtones = null;
        if (job.kind === "colorBalance" && settings.hasKey(id("midtoneLevels"))) {
            midtones = settings.getList(id("midtoneLevels"));
        }
        for (name in KINDS[job.kind]) {
            values[name] = midtones ? midtones.getInteger(Number(name)) : number(settings, name);
            known = known || values[name] !== null;
        }
        if (!known && job.kind === "brightnessEvent") {
            var json = exported(layer);
            for (name in KINDS[job.kind]) {
                var match = new RegExp('"' + name + '":\\s*(-?[0-9.]+)').exec(json);
                values[name] = match ? Number(match[1]) : null;
                known = known || match !== null;
            }
        }
        if (!known && memo && memo.layer === layer.id && memo.kind === job.kind) {
            return memo.values;
        }
        for (name in KINDS[job.kind]) {
            if (values[name] === null) {
                values[name] = KINDS[job.kind][name];
            }
        }
        return values;
    }

    function settingsOf(values, layer) {
        var settings = new ActionDescriptor();
        var old = layer && layer.settings;
        if (old) {
            // Whatever else the layer is set to stays.
            settings.fromStream(old.toStream());
        }
        if (job.kind === "exposure" || job.kind === "hueSaturation") {
            settings.putEnumerated(id("presetKind"), id("presetKindType"), id("presetKindCustom"));
        }
        if (job.kind === "exposure") {
            settings.putDouble(id("exposure"), values.exposure);
            settings.putDouble(id("offset"), values.offset);
            settings.putDouble(id("gammaCorrection"), values.gammaCorrection);
        } else if (job.kind === "hueSaturation") {
            var master = new ActionDescriptor();
            master.putEnumerated(id("channel"), id("channel"), id("composite"));
            master.putInteger(id("hue"), values.hue);
            master.putInteger(id("saturation"), values.saturation);
            master.putInteger(id("lightness"), values.lightness);
            var channels = new ActionList();
            channels.putObject(id("hueSatAdjustmentV2"), master);
            if (old && old.hasKey(id("adjustment"))) {
                var present = old.getList(id("adjustment"));
                for (var range = 0; range < present.count; range++) {
                    if (range !== masterIndex(present)) {
                        channels.putObject(
                            present.getObjectType(range),
                            present.getObjectValue(range)
                        );
                    }
                }
            }
            settings.putBoolean(id("colorize"), old ? flag(old, "colorize") : false);
            settings.putList(id("adjustment"), channels);
        } else if (job.kind === "colorBalance") {
            var names = ["shadowLevels", "midtoneLevels", "highlightLevels"];
            for (var i = 0; i < names.length; i++) {
                var levels = new ActionList();
                var before = old && old.hasKey(id(names[i])) ? old.getList(id(names[i])) : null;
                for (var color = 0; color < 3; color++) {
                    var kept = before ? before.getInteger(color) : 0;
                    levels.putInteger(i === 1 ? values[color] : kept);
                }
                settings.putList(id(names[i]), levels);
            }
            var luminosity = true;
            if (old && old.hasKey(id("preserveLuminosity"))) {
                luminosity = flag(old, "preserveLuminosity");
            }
            settings.putBoolean(id("preserveLuminosity"), luminosity);
        } else if (job.kind === "light") {
            var key = keyLike(old, job.key);
            if (key === null) {
                throw new Error("no " + job.key + " among " + namesIn(old));
            }
            putNumber(settings, key, values[job.key]);
        } else {
            for (var name in values) {
                // Older versions know no temperature and tint.
                var newer = name === "temperature" || name === "tint";
                if (!newer || name === job.key || values[name] !== 0) {
                    putNumber(settings, id(name), values[name]);
                }
            }
            if (job.kind === "vibrance" && !old) {
                // The method without which temperature and tint do nothing.
                settings.putBoolean(id("useLegacy"), false);
            }
            if (job.kind === "brightnessEvent") {
                settings.putBoolean(id("useLegacy"), old ? flag(old, "useLegacy") : false);
            }
        }
        return settings;
    }

    function putNumber(settings, key, value) {
        if (settings.hasKey(key) && settings.getType(key) === DescValueType.DOUBLETYPE) {
            settings.putDouble(key, value);
        } else {
            settings.putInteger(key, value);
        }
    }

    function namesIn(settings) {
        var names = [];
        for (var i = 0; i < settings.count; i++) {
            names.push(typeIDToStringID(settings.getKey(i)));
        }
        return names.join(" ");
    }

    // Photoshop records grain as a content layer and the older kinds as adjustment
    // layers.
    function layerClass() {
        return id(job.kind === "grainAdjustment" ? "contentLayer" : "adjustmentLayer");
    }

    function make(values, clipped) {
        var reference = new ActionReference();
        reference.putClass(layerClass());
        var layer = new ActionDescriptor();
        if (clipped) {
            layer.putBoolean(id("group"), true);
        }
        if (job.kind === "light") {
            var mode = new ActionDescriptor();
            mode.putEnumerated(
                id("brightnessMode"),
                id("brightnessMode"),
                id("brightnessModeLight")
            );
            layer.putObject(id("type"), classOf(job.kind), mode);
        } else if (MADE_AS_THEY_ARE[job.kind]) {
            layer.putClass(id("type"), classOf(job.kind));
        } else {
            layer.putObject(id("type"), classOf(job.kind), settingsOf(values, null));
        }
        var request = new ActionDescriptor();
        request.putReference(id("null"), reference);
        request.putObject(id("using"), layerClass(), layer);
        executeAction(id("make"), request, DialogModes.NO);
    }

    function change(values, layer) {
        var reference = new ActionReference();
        reference.putEnumerated(layerClass(), id("ordinal"), id("targetEnum"));
        var request = new ActionDescriptor();
        request.putReference(id("null"), reference);
        request.putObject(id("to"), classOf(job.kind), settingsOf(values, layer));
        executeAction(id("set"), request, DialogModes.NO);
    }

    function select(layer) {
        if (selectedLayer().id === layer.id) {
            return;
        }
        var reference = new ActionReference();
        reference.putIdentifier(id("layer"), layer.id);
        var request = new ActionDescriptor();
        request.putReference(id("null"), reference);
        request.putBoolean(id("makeVisible"), false);
        executeAction(id("select"), request, DialogModes.NO);
    }

    // One turn of the wheel is many changes. Each takes back the one before it, so
    // that the turn leaves one step in the history and one undo reverts it. That also
    // brings back which layer was selected then.
    function takeBack(memo, layer) {
        var states = app.activeDocument.historyStates;
        if (
            job.continues &&
            memo &&
            memo.changed &&
            memo.layer === layer.id &&
            memo.states === states.length &&
            states.length > 1 &&
            app.activeDocument.activeHistoryState == states[states.length - 1]
        ) {
            app.activeDocument.activeHistoryState = states[states.length - 2];
        }
    }

    // "document:layer:kind:changed:states:value:value:..."
    function parseMemo() {
        var parts = job.memo.split(":");
        if (parts.length < 5 || Number(parts[0]) !== app.activeDocument.id) {
            return null;
        }
        var memo = {
            layer: Number(parts[1]),
            kind: parts[2],
            changed: parts[3] === "1",
            states: Number(parts[4]),
            values: {}
        };
        var index = 5;
        for (var name in KINDS[memo.kind] || {}) {
            memo.values[name] = Number(parts[index++]);
        }
        return memo;
    }

    function memoOf(layer, changed, values) {
        var document = app.activeDocument;
        var parts = [document.id, layer, job.kind, changed ? 1 : 0, document.historyStates.length];
        for (var name in values) {
            parts.push(values[name]);
        }
        return parts.join(":");
    }

    // In hundredths, where the steps add up exactly.
    function stepped(value) {
        var now = Math.round(value * 100);
        if (job.steps === 0) {
            return now;
        }
        return Math.max(job.min, Math.min(job.max, now + job.steps * job.step));
    }

    function turnLayerValue(memo) {
        var layer = app.activeDocument.activeLayer;
        var turned = { id: layer.id };
        // Photoshop stores 256 levels of it and shows whole percents.
        var now = Math.round(layer[job.key]);
        var next = stepped(now) / 100;
        var changed = next !== now;
        if (changed) {
            takeBack(memo, turned);
            select(turned);
            app.activeDocument.activeLayer[job.key] = next;
            app.refresh();
        }
        var own = changed || keepsChange(memo, turned.id);
        return next * 100 + "|" + memoOf(turned.id, own, {});
    }

    // Nothing was changed this time, as at the end of the range, and the state
    // before is still this turn's own.
    function keepsChange(memo, layer) {
        return !!(job.continues && memo && memo.changed && memo.layer === layer);
    }

    function turnAdjustment(memo) {
        var selected = selectedLayer();
        var clipped = selected.kind ? selected.clipped : !selected.background;
        var target = findTarget(selected, clipped);
        var values = target ? readValues(target, memo) : {};
        if (!target) {
            for (var name in KINDS[job.kind]) {
                values[name] = KINDS[job.kind][name];
            }
        }
        var now = Math.round(values[job.key] * 100);
        var next = stepped(values[job.key]);
        if (next === now) {
            return target
                ? now + "|" + memoOf(target.id, keepsChange(memo, target.id), values)
                : now + "|";
        }
        if (!target && MADE_AS_THEY_ARE[job.kind]) {
            return turnNewLayer(clipped);
        }
        values[job.key] = next / 100;
        var made = !target;
        if (!made) {
            takeBack(memo, target);
            select(target);
            change(values, target);
        } else {
            make(values, clipped);
            target = selectedLayer();
        }
        app.refresh();
        // Making the layer stays a step of its own.
        return next + "|" + memoOf(target.id, !made, values);
    }

    function turnNewLayer(clipped) {
        var before = app.activeDocument.activeHistoryState;
        try {
            make(null, clipped);
            var target = selectedLayer();
            if (target.kind !== job.kind) {
                throw new Error("made " + target.kind + " in place of " + job.kind);
            }
            var values = readValues(target, null);
            var next = stepped(values[job.key]);
            values[job.key] = next / 100;
            change(values, target);
            app.refresh();
            return next + "|" + memoOf(target.id, true, values);
        } catch (refused) {
            // Leave no layer behind that does nothing.
            app.activeDocument.activeHistoryState = before;
            throw refused;
        }
    }

    try {
        if (app.documents.length === 0) {
            return "";
        }
        var memo = parseMemo();
        return job.kind === "layer" ? turnLayerValue(memo) : turnAdjustment(memo);
    } catch (error) {
        return "!" + error;
    }
})
