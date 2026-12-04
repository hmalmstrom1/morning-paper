import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.plasma5support as Plasma5Support
import org.kde.plasma.components as PlasmaComponents3
import org.kde.plasma.extras as PlasmaExtras
import org.kde.kirigami as Kirigami

PlasmoidItem {
    id: root

    property int unread: 0
    property var latest: []
    property bool busy: false

    // `morning-paper-status` must be on PATH (installed by `just install`).
    readonly property string statusCmd: "morning-paper-status"

    toolTipMainText: "Morning Paper"
    toolTipSubText: root.unread > 0
        ? i18ncp("unread count", "%1 unread article", "%1 unread articles", root.unread)
        : i18n("All caught up")

    switchWidth: Kirigami.Units.gridUnit * 20
    switchHeight: Kirigami.Units.gridUnit * 20

    Plasma5Support.DataSource {
        id: exec
        engine: "executable"
        connectedSources: []
        onNewData: (sourceName, data) => {
            if (sourceName === root.statusCmd + " json"
                    && data["exit code"] === 0) {
                try {
                    const d = JSON.parse(data["stdout"] || "{}")
                    root.unread = d.unread || 0
                    root.latest = d.latest || []
                } catch (e) {
                    console.warn("morning-paper: bad status json", e)
                }
            }
            disconnectSource(sourceName)
            root.busy = false
            // Any other command (refresh / mark-all-read / open) changed
            // state — re-poll so the badge and list stay current.
            if (sourceName !== root.statusCmd + " json") {
                pollTimer.restart()
            }
        }
    }

    function run(cmd) {
        busy = true
        exec.connectSource(root.statusCmd + " " + cmd)
    }

    function poll() {
        exec.connectSource(root.statusCmd + " json")
    }

    Timer {
        id: pollTimer
        interval: 60000
        repeat: true
        running: true
        triggeredOnStart: true
        onTriggered: root.poll()
    }

    compactRepresentation: Item {
        Kirigami.Icon {
            anchors.centerIn: parent
            width: Math.min(parent.width, parent.height)
            height: width
            source: "feed-subscribe"
            active: compactMouse.containsMouse
        }

        Rectangle {
            visible: root.unread > 0
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            width: Math.max(badgeText.implicitWidth + 6, height)
            height: Math.max(badgeText.implicitHeight + 2, Kirigami.Units.gridUnit * 0.6)
            radius: height / 2
            color: Kirigami.Theme.highlightColor

            PlasmaComponents3.Label {
                id: badgeText
                anchors.centerIn: parent
                text: root.unread > 99 ? "99+" : root.unread
                font.pixelSize: 9
                color: Kirigami.Theme.highlightedTextColor
            }
        }

        MouseArea {
            id: compactMouse
            anchors.fill: parent
            hoverEnabled: true
            onClicked: root.expanded = !root.expanded
        }
    }

    fullRepresentation: ColumnLayout {
        Layout.preferredWidth: Kirigami.Units.gridUnit * 22
        Layout.preferredHeight: Kirigami.Units.gridUnit * 22
        spacing: Kirigami.Units.smallSpacing

        PlasmaExtras.Heading {
            level: 4
            text: i18n("Morning Paper")
            Layout.leftMargin: Kirigami.Units.smallSpacing
        }

        PlasmaComponents3.ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true

            ListView {
                clip: true
                model: root.latest

                delegate: PlasmaComponents3.ItemDelegate {
                    width: ListView.view.width
                    onClicked: {
                        root.run("open " + modelData.id)
                        root.expanded = false
                    }

                    contentItem: ColumnLayout {
                        spacing: 0
                        PlasmaComponents3.Label {
                            Layout.fillWidth: true
                            text: modelData.title
                            elide: Text.ElideRight
                            wrapMode: Text.NoWrap
                        }
                        PlasmaComponents3.Label {
                            Layout.fillWidth: true
                            text: modelData.feed_title
                            elide: Text.ElideRight
                            opacity: 0.6
                            font.pointSize: Kirigami.Theme.smallFont.pointSize
                        }
                    }
                }

                PlasmaExtras.PlaceholderMessage {
                    anchors.centerIn: parent
                    width: parent.width - Kirigami.Units.largeSpacing * 4
                    visible: root.latest.length === 0
                    text: root.busy ? i18n("Loading…") : i18n("All caught up")
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing

            PlasmaComponents3.Label {
                text: root.unread > 0
                    ? i18ncp("unread count", "%1 unread", "%1 unread", root.unread)
                    : ""
                opacity: 0.7
            }

            Item { Layout.fillWidth: true }

            PlasmaComponents3.Button {
                text: i18n("Refresh")
                icon.name: "view-refresh"
                enabled: !root.busy
                onClicked: root.run("refresh")
            }
            PlasmaComponents3.Button {
                text: i18n("Mark all read")
                icon.name: "mail-mark-read"
                visible: root.unread > 0
                onClicked: root.run("mark-all-read")
            }
            PlasmaComponents3.Button {
                text: i18n("Open")
                icon.name: "window-new"
                onClicked: {
                    root.run("open-app")
                    root.expanded = false
                }
            }
        }
    }
}
