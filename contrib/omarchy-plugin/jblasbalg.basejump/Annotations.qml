import QtQuick
import Quickshell
import Quickshell.Wayland
import qs.Commons
import qs.Commons as Commons

// Coach mode's overlay: the agent's `annotate` actions, drawn over the desktop
// without touching it. A full-screen, click-through layer surface — the mask is
// empty so every pointer event still reaches the windows underneath.
//
// Coordinates arrive in logical display space, the same space the planner picks
// them in, so they map straight onto this surface.
PanelWindow {
  id: root

  property var annotations: []
  property color accent: Commons.Color.accent
  property string fontFamily: Style.font.family

  readonly property bool hasAny: annotations.length > 0

  visible: hasAny
  color: "transparent"
  exclusionMode: ExclusionMode.Ignore
  WlrLayershell.namespace: "basejump-annotations"
  WlrLayershell.layer: WlrLayer.Overlay
  WlrLayershell.keyboardFocus: WlrKeyboardFocus.None

  anchors {
    top: true
    bottom: true
    left: true
    right: true
  }

  // Visual only: let every click through to what is being annotated.
  mask: Region {}

  Repeater {
    model: root.annotations

    Item {
      id: mark
      required property var modelData

      readonly property real ax: Number(modelData.x || 0)
      readonly property real ay: Number(modelData.y || 0)
      readonly property real aw: Number(modelData.width || 0)
      readonly property real ah: Number(modelData.height || 0)
      readonly property string shape: String(modelData.shape || "circle")
      readonly property string label: String(modelData.label || "")
      readonly property bool arrow: modelData.to_x !== null && modelData.to_x !== undefined

      visible: root.hasAny

      // A circle/box around a target: the box is the element's rect, grown a
      // little so the ring clears it.
      Rectangle {
        visible: !mark.arrow
        x: mark.ax - Style.space(6)
        y: mark.ay - Style.space(6)
        width: Math.max(Style.space(24), mark.aw + Style.space(12))
        height: Math.max(Style.space(24), mark.ah + Style.space(12))
        radius: mark.shape === "box" ? Style.space(6) : width / 2
        color: "transparent"
        border.color: root.accent
        border.width: Math.max(2, Style.space(3))
      }

      // An arrow to a point: a line from (x,y) to (to_x,to_y).
      Rectangle {
        visible: mark.arrow
        x: mark.ax
        y: mark.ay - height / 2
        width: Math.hypot(Number(mark.modelData.to_x || 0) - mark.ax, Number(mark.modelData.to_y || 0) - mark.ay)
        height: Math.max(2, Style.space(3))
        color: root.accent
        transformOrigin: Item.Left
        rotation: Math.atan2(Number(mark.modelData.to_y || 0) - mark.ay, Number(mark.modelData.to_x || 0) - mark.ax) * 180 / Math.PI
        antialiasing: true
      }

      // The label rides above the mark, on a chip so it stays readable on any
      // wallpaper. The planner writes full sentences, so the chip is capped and
      // the text elides, and it never runs off the edge of the output.
      Rectangle {
        id: chip
        visible: mark.label !== ""
        readonly property real maxChipWidth: Style.space(420)
        readonly property real anchorX: mark.arrow ? Number(mark.modelData.to_x || 0) : mark.ax - Style.space(6)
        readonly property real anchorY: mark.arrow ? Number(mark.modelData.to_y || 0) : mark.ay - Style.space(6)
        x: Math.max(Style.space(8), Math.min(anchorX, root.width - width - Style.space(8)))
        y: Math.max(Style.space(8), anchorY - height - Style.space(4))
        width: Math.min(chipText.implicitWidth + Style.space(14), maxChipWidth)
        height: chipText.implicitHeight + Style.space(8)
        radius: Style.space(6)
        color: Commons.Color.popups.background

        Text {
          id: chipText
          textFormat: Text.PlainText
          anchors.centerIn: parent
          width: Math.min(implicitWidth, chip.maxChipWidth - Style.space(14))
          elide: Text.ElideRight
          text: mark.label
          color: root.accent
          font.family: root.fontFamily
          font.pixelSize: Style.font.bodySmall
          font.bold: true
        }
      }
    }
  }
}
