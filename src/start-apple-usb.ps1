$service = Get-Service -Name 'Apple Mobile Device Service' -ErrorAction SilentlyContinue
if ($service -and $service.Status -eq 'Stopped') {
    try {
        Start-Service -InputObject $service -ErrorAction Stop
        Write-Output 'Started Apple Mobile Device Service.'
        exit 0
    } catch {
        Write-Output 'Windows could not start Apple Mobile Device Service. Check services.msc.'
    }
}

$app = Get-StartApps | Where-Object { $_.AppID -like 'AppleInc.AppleDevices_nzyj5cx40ttqa!*' } | Select-Object -First 1
if ($app) {
    Write-Output 'Opening Apple Devices. Unlock your iPad and tap Trust if prompted.'
    Start-Process -FilePath (Join-Path $env:SystemRoot 'explorer.exe') -ArgumentList ('shell:AppsFolder\' + $app.AppID) -ErrorAction Stop
    exit 0
}
exit 1
