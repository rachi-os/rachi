// Generated from the schema of crates/rachi-theme (see its README); do not edit by hand.
import QtQml
import Rachi.Ui

// One assignment per property of the Theme interface; `flat` is the checked theme by property path.
QtObject {
    // The theme writes a colour with alpha as #RRGGBBAA, QML reads eight digits as #AARRGGBB.
    function color(text) {
        return text.length === 9 ? "#" + text.slice(7) + text.slice(1, 7) : text
    }

    function shadow(value) {
        return Object.assign({}, value, { color: color(value.color) })
    }

    function fill(flat) {
        Theme.color.bg.base = color(flat["color.bg.base"])
        Theme.color.bg.sunken = color(flat["color.bg.sunken"])
        Theme.color.bg.raised = color(flat["color.bg.raised"])
        Theme.color.bg.overlay = color(flat["color.bg.overlay"])
        Theme.color.bg.scrim = color(flat["color.bg.scrim"])
        Theme.color.fg.primary = color(flat["color.fg.primary"])
        Theme.color.fg.secondary = color(flat["color.fg.secondary"])
        Theme.color.fg.muted = color(flat["color.fg.muted"])
        Theme.color.fg.onAccent = color(flat["color.fg.onAccent"])
        Theme.color.fg.disabled = color(flat["color.fg.disabled"])
        Theme.color.border.subtle = color(flat["color.border.subtle"])
        Theme.color.border.strong = color(flat["color.border.strong"])
        Theme.color.border.focus = color(flat["color.border.focus"])
        Theme.color.accent.fg = color(flat["color.accent.fg"])
        Theme.color.accent.bg = color(flat["color.accent.bg"])
        Theme.color.accent.hover = color(flat["color.accent.hover"])
        Theme.color.accent.press = color(flat["color.accent.press"])
        Theme.color.state.hover = color(flat["color.state.hover"])
        Theme.color.state.press = color(flat["color.state.press"])
        Theme.color.state.selected = color(flat["color.state.selected"])
        Theme.color.state.focusRing = color(flat["color.state.focusRing"])
        Theme.color.island.bg = color(flat["color.island.bg"])
        Theme.color.island.primary = color(flat["color.island.primary"])
        Theme.color.island.secondary = color(flat["color.island.secondary"])
        Theme.color.island.muted = color(flat["color.island.muted"])
        Theme.color.island.accent = color(flat["color.island.accent"])
        Theme.color.island.danger = color(flat["color.island.danger"])
        Theme.color.island.selected = color(flat["color.island.selected"])
        Theme.color.island.selectedText = color(flat["color.island.selectedText"])
        Theme.color.island.raised = color(flat["color.island.raised"])
        Theme.color.island.hover = color(flat["color.island.hover"])
        Theme.color.island.line = color(flat["color.island.line"])
        Theme.color.island.lineStrong = color(flat["color.island.lineStrong"])
        Theme.color.island.focus = color(flat["color.island.focus"])
        Theme.color.status.success.fg = color(flat["color.status.success.fg"])
        Theme.color.status.success.bg = color(flat["color.status.success.bg"])
        Theme.color.status.success.border = color(flat["color.status.success.border"])
        Theme.color.status.warning.fg = color(flat["color.status.warning.fg"])
        Theme.color.status.warning.bg = color(flat["color.status.warning.bg"])
        Theme.color.status.warning.border = color(flat["color.status.warning.border"])
        Theme.color.status.danger.fg = color(flat["color.status.danger.fg"])
        Theme.color.status.danger.bg = color(flat["color.status.danger.bg"])
        Theme.color.status.danger.border = color(flat["color.status.danger.border"])
        Theme.color.status.info.fg = color(flat["color.status.info.fg"])
        Theme.color.status.info.bg = color(flat["color.status.info.bg"])
        Theme.color.status.info.border = color(flat["color.status.info.border"])
        Theme.space.xxs = flat["space.xxs"]
        Theme.space.xs = flat["space.xs"]
        Theme.space.s = flat["space.s"]
        Theme.space.m = flat["space.m"]
        Theme.space.l = flat["space.l"]
        Theme.space.xl = flat["space.xl"]
        Theme.radius.xs = flat["radius.xs"]
        Theme.radius.s = flat["radius.s"]
        Theme.radius.m = flat["radius.m"]
        Theme.radius.l = flat["radius.l"]
        Theme.radius.full = flat["radius.full"]
        Theme.type.family.sans = flat["type.family.sans"]
        Theme.type.family.mono = flat["type.family.mono"]
        Theme.type.size.caption = flat["type.size.caption"]
        Theme.type.size.bodyS = flat["type.size.bodyS"]
        Theme.type.size.body = flat["type.size.body"]
        Theme.type.size.bodyL = flat["type.size.bodyL"]
        Theme.type.size.titleS = flat["type.size.titleS"]
        Theme.type.size.title = flat["type.size.title"]
        Theme.type.size.display = flat["type.size.display"]
        Theme.type.weight.regular = flat["type.weight.regular"]
        Theme.type.weight.medium = flat["type.weight.medium"]
        Theme.type.weight.semibold = flat["type.weight.semibold"]
        Theme.type.lineHeight.tight = flat["type.lineHeight.tight"]
        Theme.type.lineHeight.normal = flat["type.lineHeight.normal"]
        Theme.type.lineHeight.relaxed = flat["type.lineHeight.relaxed"]
        Theme.motion.duration.instant = flat["motion.duration.instant"]
        Theme.motion.duration.fast = flat["motion.duration.fast"]
        Theme.motion.duration.normal = flat["motion.duration.normal"]
        Theme.motion.duration.slow = flat["motion.duration.slow"]
        Theme.motion.duration.island = flat["motion.duration.island"]
        Theme.motion.duration.wave = flat["motion.duration.wave"]
        Theme.motion.delay.show = flat["motion.delay.show"]
        Theme.motion.delay.hide = flat["motion.delay.hide"]
        Theme.motion.delay.grace = flat["motion.delay.grace"]
        Theme.motion.delay.hold = flat["motion.delay.hold"]
        Theme.motion.easing.standard = flat["motion.easing.standard"]
        Theme.motion.easing.decelerate = flat["motion.easing.decelerate"]
        Theme.motion.easing.accelerate = flat["motion.easing.accelerate"]
        Theme.motion.easing.linear = flat["motion.easing.linear"]
        Theme.motion.easing.island = flat["motion.easing.island"]
        Theme.motion.spring.snappy = flat["motion.spring.snappy"]
        Theme.effects.elevation = ({ "0": shadow(flat["effects.elevation"]["0"]), "1": shadow(flat["effects.elevation"]["1"]), "2": shadow(flat["effects.elevation"]["2"]), "3": shadow(flat["effects.elevation"]["3"]), "4": shadow(flat["effects.elevation"]["4"]) })
        Theme.effects.blur.panel = flat["effects.blur.panel"]
        Theme.effects.blur.overlay = flat["effects.blur.overlay"]
        Theme.effects.opacity.bar = flat["effects.opacity.bar"]
        Theme.effects.opacity.island = flat["effects.opacity.island"]
        Theme.component.barPanel.height.s = flat["component.barPanel.height.s"]
        Theme.component.barPanel.height.m = flat["component.barPanel.height.m"]
        Theme.component.barPanel.height.l = flat["component.barPanel.height.l"]
        Theme.component.barPanel.textSize.s = flat["component.barPanel.textSize.s"]
        Theme.component.barPanel.textSize.m = flat["component.barPanel.textSize.m"]
        Theme.component.barPanel.textSize.l = flat["component.barPanel.textSize.l"]
        Theme.component.barPanel.padding = flat["component.barPanel.padding"]
        Theme.component.barPanel.paddingTight = flat["component.barPanel.paddingTight"]
        Theme.component.barPanel.gap = flat["component.barPanel.gap"]
        Theme.component.barPanel.islandGap = flat["component.barPanel.islandGap"]
        Theme.component.barPanel.zoneGap = flat["component.barPanel.zoneGap"]
        Theme.component.barPanel.radius = flat["component.barPanel.radius"]
        Theme.component.barPanel.floatingInset = flat["component.barPanel.floatingInset"]
        Theme.component.barPanel.border.width = flat["component.barPanel.border.width"]
        Theme.component.island.openWidthCenter = flat["component.island.openWidthCenter"]
        Theme.component.island.openWidthSide = flat["component.island.openWidthSide"]
        Theme.component.island.openRadius = flat["component.island.openRadius"]
        Theme.component.island.buttonSize = flat["component.island.buttonSize"]
        Theme.component.island.buttonGap = flat["component.island.buttonGap"]
        Theme.component.island.buttonPitch = flat["component.island.buttonPitch"]
        Theme.component.island.tileHeight = flat["component.island.tileHeight"]
        Theme.component.island.tileGap = flat["component.island.tileGap"]
        Theme.component.island.tileRadius = flat["component.island.tileRadius"]
        Theme.component.island.padding = flat["component.island.padding"]
        Theme.component.island.paddingEnd = flat["component.island.paddingEnd"]
        Theme.component.island.closeSize = flat["component.island.closeSize"]
        Theme.component.island.columns = flat["component.island.columns"]
        Theme.component.island.fadeStart = flat["component.island.fadeStart"]
        Theme.component.icon.size.s = flat["component.icon.size.s"]
        Theme.component.icon.size.m = flat["component.icon.size.m"]
        Theme.component.icon.size.l = flat["component.icon.size.l"]
        Theme.ui.scheme = flat["ui.scheme"]
        Theme.ui.effects = flat["ui.effects"]
        Theme.ui.motion = flat["ui.motion"]
    }
}
