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
    readonly property var first: phones.length > 0 ? phones[0] : null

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

    fullRepresentation: Item {
      Layout.minimumWidth: Kirigami.Units.gridUnit * 16
      Layout.minimumHeight: Kirigami.Units.gridUnit * 8
      implicitWidth: Kirigami.Units.gridUnit * 18
      implicitHeight: Kirigami.Units.gridUnit * 14
      ColumnLayout {
        anchors.fill: parent
        anchors.margins: Kirigami.Units.largeSpacing
        spacing: Kirigami.Units.largeSpacing

        PlasmaComponents.Label {
            visible: root.problem !== "" || root.phones.length === 0
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: root.problem !== "" ? root.problem : "No device paired"
        }
        Repeater {
            model: root.phones
            delegate: ColumnLayout {
                Layout.fillWidth: true
                spacing: 0
                PlasmaComponents.Label {
                    text: modelData.name
                    font.bold: true
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
                PlasmaComponents.Label {
                    text: modelData.words
                    opacity: modelData.ready ? 1 : 0.7
                    Layout.fillWidth: true
                }
                PlasmaComponents.Label {
                    visible: modelData.live !== null
                    text: "● " + modelData.live
                    Layout.fillWidth: true
                    elide: Text.ElideRight
                }
            }
        }
        Item { Layout.fillHeight: true }
        PlasmaComponents.Button {
            text: "Open DeskLink"
            icon.name: "derx06.desklink.com"
            Layout.alignment: Qt.AlignRight
            onClicked: opener.connectSource("desklink")
        }
      }
    }
}
