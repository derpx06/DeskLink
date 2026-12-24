// DeskLink panel widget, read-only: each paired phone's state and battery, and "Open DeskLink".
// Data: `desklink --status-json` every 5 s (the tray tooltip's facts; no verbs, nothing is sent
// to a phone). Without a running DeskLink it says so. The tray item stays the other surface.
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PlasmaComponents
import org.kde.plasma.plasma5support as P5Support
import org.kde.kirigami as Kirigami

PlasmoidItem {
    id: root

    property var phones: []
    property string problem: ""
    readonly property var first: phones.find(p => p.ready) || phones[0] || null

    function show(stdout) {
        try {
            const answer = JSON.parse(stdout);
            phones = answer.devices || [];
            problem = answer.error || "";
        } catch (e) {
            phones = [];
            problem = "DeskLink is not answering";
        }
    }

    Plasmoid.icon: "derx06.desklink.com"
    toolTipMainText: "DeskLink"
    toolTipSubText: problem !== "" ? problem : (phones.length === 0 ? "No device paired"
        : phones.map(p => p.name + " · " + p.words).join("\n"))

    P5Support.DataSource {
        id: status
        engine: "executable"
        connectedSources: ["desklink --status-json"]
        interval: 5000
        onNewData: (source, data) => root.show(data["stdout"])
    }
    P5Support.DataSource {
        id: opener
        engine: "executable"
        onNewData: (source, data) => disconnectSource(source)
    }

    compactRepresentation: MouseArea {
        onClicked: root.expanded = !root.expanded
        RowLayout {
            anchors.centerIn: parent
            spacing: Kirigami.Units.smallSpacing
            Kirigami.Icon {
                source: "derx06.desklink.com"
                implicitWidth: Kirigami.Units.iconSizes.smallMedium
                implicitHeight: implicitWidth
                opacity: root.first && root.first.ready ? 1 : 0.5
            }
            PlasmaComponents.Label {
                visible: root.first !== null && root.first.battery !== null
                text: root.first && root.first.battery !== null ? root.first.battery + "%" : ""
            }
        }
    }

    // DeskLink's own look (ui-kit.css tokens): serif names, an ultramarine accent, a green "connected"
    // dot, rounded cards. Surfaces and text come from the Plasma theme, so light and dark both follow it.
    readonly property bool dark: Kirigami.Theme.backgroundColor.hslLightness < 0.5
    readonly property color accent: dark ? "#7F8CF5" : "#3b47d1"
    readonly property color textOnAccent: dark ? "#0F1659" : "#FFFFFF"
    readonly property color good: dark ? "#6FD3A0" : "#1E7A4F"
    // The app's display face; the first one installed, else the system serif.
    readonly property string serifFamily: {
        const have = Qt.fontFamilies();
        for (const f of ["Instrument Serif", "Iowan Old Style", "Georgia", "DejaVu Serif"])
            if (have.indexOf(f) >= 0) return f;
        return "serif";
    }

    // "Connected · 84% · charging · Wi-Fi" -> "Connected · Wi-Fi": the battery has its own chip.
    function statusLine(words) {
        return words.split(" · ").filter(p => !/%$/.test(p) && p !== "charging").join(" · ");
    }

    fullRepresentation: Item {
      Layout.minimumWidth: Kirigami.Units.gridUnit * 16
      Layout.minimumHeight: Kirigami.Units.gridUnit * 8
      implicitWidth: Kirigami.Units.gridUnit * 19
      implicitHeight: Kirigami.Units.gridUnit * 15
      ColumnLayout {
        anchors.fill: parent
        anchors.margins: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.largeSpacing

        PlasmaComponents.Label {
            visible: root.problem !== "" || root.phones.length === 0
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            font.family: root.serifFamily
            font.pointSize: Kirigami.Theme.defaultFont.pointSize * 1.5
            text: root.problem !== "" ? root.problem : "No device paired"
        }
        Repeater {
            model: root.phones
            delegate: Rectangle {
                id: card
                Layout.fillWidth: true
                implicitHeight: cardColumn.implicitHeight + Kirigami.Units.largeSpacing * 2
                radius: Kirigami.Units.gridUnit * 0.75
                color: Kirigami.Theme.alternateBackgroundColor
                border.width: 1
                border.color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g,
                                      Kirigami.Theme.textColor.b, 0.12)
                ColumnLayout {
                    id: cardColumn
                    anchors.fill: parent
                    anchors.margins: Kirigami.Units.largeSpacing
                    spacing: Kirigami.Units.smallSpacing
                    RowLayout {
                        Layout.fillWidth: true
                        PlasmaComponents.Label {
                            text: modelData.name
                            font.family: root.serifFamily
                            font.pointSize: Kirigami.Theme.defaultFont.pointSize * 1.7
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                        Rectangle {
                            id: chip
                            visible: modelData.battery !== null
                            radius: height / 2
                            color: Qt.rgba(root.accent.r, root.accent.g, root.accent.b, 0.16)
                            implicitHeight: chipText.implicitHeight + Kirigami.Units.smallSpacing
                            implicitWidth: chipText.implicitWidth + Kirigami.Units.largeSpacing
                            PlasmaComponents.Label {
                                id: chipText
                                anchors.centerIn: parent
                                color: root.accent
                                font.bold: true
                                text: modelData.battery + "%" + (modelData.charging ? " ⚡" : "")
                            }
                        }
                    }
                    RowLayout {
                        spacing: Kirigami.Units.smallSpacing
                        Rectangle {
                            width: Kirigami.Units.gridUnit * 0.6
                            height: width
                            radius: width / 2
                            color: modelData.ready ? root.good : Kirigami.Theme.disabledTextColor
                        }
                        PlasmaComponents.Label {
                            text: root.statusLine(modelData.words)
                            opacity: modelData.ready ? 1 : 0.7
                            elide: Text.ElideRight
                            Layout.fillWidth: true
                        }
                    }
                    PlasmaComponents.Label {
                        visible: modelData.live !== null
                        text: modelData.live !== null ? modelData.live : ""
                        opacity: 0.7
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                }
            }
        }
        Item { Layout.fillHeight: true }
        PlasmaComponents.AbstractButton {
            id: open
            Layout.alignment: Qt.AlignRight
            onClicked: opener.connectSource("desklink")
            contentItem: Text {
                text: "Open DeskLink"
                color: root.textOnAccent
                font.bold: true
                font.pointSize: Kirigami.Theme.defaultFont.pointSize
                horizontalAlignment: Text.AlignHCenter
            }
            background: Rectangle {
                radius: height / 2
                color: open.pressed ? Qt.darker(root.accent, 1.2) : (open.hovered ? Qt.lighter(root.accent, 1.1) : root.accent)
                border.width: open.activeFocus ? 2 : 0
                border.color: Kirigami.Theme.highlightColor
            }
            leftPadding: Kirigami.Units.gridUnit
            rightPadding: Kirigami.Units.gridUnit
            topPadding: Kirigami.Units.smallSpacing * 1.5
            bottomPadding: Kirigami.Units.smallSpacing * 1.5
        }
      }
    }
}
