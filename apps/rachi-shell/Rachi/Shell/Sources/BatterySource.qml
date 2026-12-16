import QtQml
import Quickshell.Services.UPower

// The battery source of the bar: the display device of UPower (19.1: the battery is read by the shell, no
// service of ours). `percent` is 0 to 100. A machine without a laptop battery, or without UPower, has a
// source that is not available. UPower sends changes; nothing is polled.
QtObject {
    readonly property var device: UPower.displayDevice
    readonly property bool available: device !== null && device.ready && device.isPresent && device.isLaptopBattery
    readonly property real percent: available ? device.percentage * 100 : NaN
    readonly property bool charging: available && (device.state === UPowerDeviceState.Charging || device.state === UPowerDeviceState.PendingCharge)
}
