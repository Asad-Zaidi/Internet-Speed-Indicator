use serde::Deserialize;
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RamModule {
    pub slot: String,
    pub capacity_bytes: u64,
    pub speed_mhz: u32,
    pub smbios_type: u32,
    pub manufacturer: String,
    pub part_number: String,
}

impl RamModule {
    pub fn memory_type_label(&self) -> &'static str {
        match self.smbios_type {
            20 => "DDR",
            21 => "DDR2",
            24 => "DDR3",
            26 => "DDR4",
            27 => "LPDDR",
            28 => "LPDDR2",
            29 => "LPDDR3",
            30 => "LPDDR4",
            34 => "DDR5",
            35 => "LPDDR5",
            _ => "Unknown",
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct PhysicalDiskInfo {
    pub model: String,
    pub media_type: String,
    pub bus_type: String,
    pub size_bytes: u64,
    pub health_status: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct VolumeInfo {
    pub letter: String,
    pub label: String,
    pub file_system: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct BatteryInfo {
    pub present: bool,
    pub name: String,
    pub manufacturer: String,
    pub charge_percent: u32,
    pub status: String,
    pub design_capacity_mwh: u64,
    pub full_charge_capacity_mwh: u64,
    pub cycle_count: u32,
}

impl BatteryInfo {
    pub fn health_percent(&self) -> Option<f32> {
        if self.design_capacity_mwh > 0 && self.full_charge_capacity_mwh > 0 {
            Some(
                (self.full_charge_capacity_mwh as f32 / self.design_capacity_mwh as f32 * 100.0)
                    .min(100.0),
            )
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SystemHardwareInfo {
    pub computer_name: String,
    pub manufacturer: String,
    pub model: String,
    pub os_name: String,
    pub os_version: String,
    pub os_build: String,
    pub uptime_text: String,
    pub bios_version: String,

    pub cpu_name: String,
    pub cpu_cores: u32,
    pub cpu_threads: u32,
    pub cpu_max_mhz: u32,
    pub gpus: Vec<String>,

    pub total_ram_bytes: u64,
    pub free_ram_bytes: u64,
    pub total_dimm_slots: u32,
    pub ram_modules: Vec<RamModule>,

    pub physical_disks: Vec<PhysicalDiskInfo>,
    pub volumes: Vec<VolumeInfo>,
    pub battery: BatteryInfo,
}

const PS_SYSTEM_INFO_SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'

$cs = Get-CimInstance Win32_ComputerSystem | Select-Object -First 1
$os = Get-CimInstance Win32_OperatingSystem | Select-Object -First 1
$bios = Get-CimInstance Win32_BIOS | Select-Object -First 1
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
$gpus = @(Get-CimInstance Win32_VideoController | ForEach-Object { $_.Name } | Where-Object { $_ })

$uptimeStr = ''
if ($os -and $os.LastBootUpTime) {
    $ts = (Get-Date) - $os.LastBootUpTime
    if ($ts.Days -gt 0) {
        $uptimeStr = "{0}d {1}h {2}m" -f $ts.Days, $ts.Hours, $ts.Minutes
    } else {
        $uptimeStr = "{0}h {1}m" -f $ts.Hours, $ts.Minutes
    }
}

$memArr = Get-CimInstance Win32_PhysicalMemoryArray | Select-Object -First 1
$dimmSlots = if ($memArr) { [uint32]$memArr.MemoryDevices } else { 0 }

$ramMods = @(Get-CimInstance Win32_PhysicalMemory | ForEach-Object {
    [PSCustomObject]@{
        slot = if ($_.DeviceLocator) { "$($_.DeviceLocator)".Trim() } else { "DIMM" }
        capacity_bytes = [uint64]$_.Capacity
        speed_mhz = if ($_.ConfiguredClockSpeed) { [uint32]$_.ConfiguredClockSpeed } elseif ($_.Speed) { [uint32]$_.Speed } else { 0 }
        smbios_type = if ($_.SMBIOSMemoryType) { [uint32]$_.SMBIOSMemoryType } else { 0 }
        manufacturer = if ($_.Manufacturer) { "$($_.Manufacturer)".Trim() } else { "Unknown" }
        part_number = if ($_.PartNumber) { "$($_.PartNumber)".Trim() } else { "" }
    }
})

$physDisks = @()
$msftDisks = @(Get-CimInstance -Namespace root\Microsoft\Windows\Storage -ClassName MSFT_PhysicalDisk)
if ($msftDisks.Count -gt 0) {
    foreach ($d in $msftDisks) {
        $media = switch ([int]$d.MediaType) {
            3 { "HDD" }
            4 { "SSD" }
            5 { "SCM" }
            default { "Unspecified" }
        }
        $bus = switch ([int]$d.BusType) {
            17 { "NVMe" }
            11 { "SATA" }
            7  { "USB" }
            8  { "RAID" }
            10 { "SAS" }
            default { "Other" }
        }
        $health = switch ([int]$d.HealthStatus) {
            0 { "Healthy" }
            1 { "Warning" }
            2 { "Unhealthy" }
            default { "Unknown" }
        }
        $physDisks += [PSCustomObject]@{
            model = "$($d.FriendlyName)".Trim()
            media_type = if ($bus -eq "NVMe" -and $media -eq "SSD") { "NVMe SSD" } else { $media }
            bus_type = $bus
            size_bytes = [uint64]$d.Size
            health_status = $health
        }
    }
} else {
    foreach ($d in @(Get-CimInstance Win32_DiskDrive)) {
        $physDisks += [PSCustomObject]@{
            model = "$($d.Model)".Trim()
            media_type = if ($d.MediaType) { "$($d.MediaType)" } else { "Disk" }
            bus_type = if ($d.InterfaceType) { "$($d.InterfaceType)" } else { "" }
            size_bytes = [uint64]$d.Size
            health_status = if ($d.Status) { "$($d.Status)" } else { "Unknown" }
        }
    }
}

$vols = @(Get-CimInstance Win32_LogicalDisk -Filter "DriveType=3" | ForEach-Object {
    [PSCustomObject]@{
        letter = "$($_.DeviceID)"
        label = if ($_.VolumeName) { "$($_.VolumeName)" } else { "Local Disk" }
        file_system = if ($_.FileSystem) { "$($_.FileSystem)" } else { "" }
        total_bytes = [uint64]$_.Size
        free_bytes = [uint64]$_.FreeSpace
    }
})

$batWin = Get-CimInstance Win32_Battery | Select-Object -First 1
$batObj = [PSCustomObject]@{
    present = $false
    name = ""
    manufacturer = ""
    charge_percent = [uint32]0
    status = "No Battery"
    design_capacity_mwh = [uint64]0
    full_charge_capacity_mwh = [uint64]0
    cycle_count = [uint32]0
}

if ($batWin) {
    $batStatic = Get-CimInstance -Namespace root\wmi -ClassName BatteryStaticData | Select-Object -First 1
    $batFull = Get-CimInstance -Namespace root\wmi -ClassName BatteryFullChargedCapacity | Select-Object -First 1
    $batCycle = Get-CimInstance -Namespace root\wmi -ClassName BatteryCycleCount | Select-Object -First 1

    $bStatus = switch ([int]$batWin.BatteryStatus) {
        1 { "Discharging" }
        2 { "AC Power (Not Charging)" }
        3 { "Fully Charged" }
        4 { "Low" }
        5 { "Critical" }
        6 { "Charging" }
        7 { "Charging & High" }
        8 { "Charging & Low" }
        9 { "Charging & Critical" }
        default { "Active" }
    }

    $designCap = if ($batStatic -and $batStatic.DesignedCapacity) { [uint64]$batStatic.DesignedCapacity } elseif ($batWin.DesignCapacity) { [uint64]$batWin.DesignCapacity } else { 0 }
    $fullCap = if ($batFull -and $batFull.FullChargedCapacity) { [uint64]$batFull.FullChargedCapacity } else { 0 }
    $cycles = if ($batCycle -and $batCycle.CycleCount) { [uint32]$batCycle.CycleCount } else { 0 }

    $batObj = [PSCustomObject]@{
        present = $true
        name = if ($batStatic -and $batStatic.DeviceName) { "$($batStatic.DeviceName)".Trim() } elseif ($batWin.Name) { "$($batWin.Name)".Trim() } else { "System Battery" }
        manufacturer = if ($batStatic -and $batStatic.ManufactureName) { "$($batStatic.ManufactureName)".Trim() } else { "" }
        charge_percent = [uint32]$batWin.EstimatedChargeRemaining
        status = $bStatus
        design_capacity_mwh = $designCap
        full_charge_capacity_mwh = $fullCap
        cycle_count = $cycles
    }
}

$totalRam = if ($os -and $os.TotalVisibleMemorySize) { [uint64]$os.TotalVisibleMemorySize * 1024 } elseif ($cs) { [uint64]$cs.TotalPhysicalMemory } else { 0 }
$freeRam = if ($os -and $os.FreePhysicalMemory) { [uint64]$os.FreePhysicalMemory * 1024 } else { 0 }

[PSCustomObject]@{
    computer_name = if ($cs) { "$($cs.Name)" } else { "" }
    manufacturer = if ($cs) { "$($cs.Manufacturer)".Trim() } else { "" }
    model = if ($cs) { "$($cs.Model)".Trim() } else { "" }
    os_name = if ($os) { "$($os.Caption)".Trim() } else { "Windows" }
    os_version = if ($os) { "$($os.Version)" } else { "" }
    os_build = if ($os) { "$($os.BuildNumber)" } else { "" }
    uptime_text = $uptimeStr
    bios_version = if ($bios) { "$($bios.SMBIOSBIOSVersion)".Trim() } else { "" }
    cpu_name = if ($cpu) { "$($cpu.Name)".Trim() } else { "" }
    cpu_cores = if ($cpu) { [uint32]$cpu.NumberOfCores } else { 0 }
    cpu_threads = if ($cpu) { [uint32]$cpu.NumberOfLogicalProcessors } else { 0 }
    cpu_max_mhz = if ($cpu) { [uint32]$cpu.MaxClockSpeed } else { 0 }
    gpus = $gpus
    total_ram_bytes = $totalRam
    free_ram_bytes = $freeRam
    total_dimm_slots = $dimmSlots
    ram_modules = $ramMods
    physical_disks = $physDisks
    volumes = $vols
    battery = $batObj
} | ConvertTo-Json -Depth 4 -Compress
"#;

/// Query Windows hardware, RAM DIMMs, storage disks/volumes, and battery health
/// on a background thread without flashing any console window.
pub fn fetch_system_info() -> Result<SystemHardwareInfo, String> {
    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            PS_SYSTEM_INFO_SCRIPT,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to invoke PowerShell CIM query: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Hardware query failed: {}", stderr.trim()));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err("Hardware query returned empty output.".to_string());
    }

    serde_json::from_str::<SystemHardwareInfo>(trimmed)
        .map_err(|e| format!("Failed to parse hardware info JSON: {e}"))
}
