# Exception/receipt behavior on the real Windows PowerShell 5.1 host.
# All network effects are fixture data, never modifications of a real NIC.
function Invoke-WbdUplink {
    param([string]$Operation,[string]$AdapterId,[string]$Peer,[bool]$Prefer,[bool]$Local,[bool]$Confirmed)
    $ErrorActionPreference='Stop'
    $r=[ordered]@{Ok=$true;State=$true;Message='inventory';RemovedVnic=''}
    switch ($Operation) {
        'List' {}
        'Apply' {
            # Routine lookup can fail non-terminating and yield no error
            # stream entry in a hosted runspace.
            Write-Error 'optional lookup missing' -ErrorAction SilentlyContinue
            if ($AdapterId -eq 'other') {
                try {throw 'previous configuration must be removed'}
                catch {$r.Ok=$false;$r.Message=$_.Exception.Message}
            } else {$r.Message='configured'}
        }
        'Undo' {
            # The backend continues after a handled lookup; the final
            # state is authoritative (and the parent receives its GUID).
            try {throw 'optional read before cleanup'} catch {}
            Write-Error 'optional address missing' -ErrorAction SilentlyContinue
            $r.State=$false;$r.Message='removed';$r.RemovedVnic='11111111-2222-3333-4444-555555555555'
        }
        'Check' { Write-Error 'unhandled inventory failure' -ErrorAction Continue;return }
        'ListExternal' { 'extraneous output' }
        'InspectHyperV' { '{ "Ok": true }';return }
    }
    $r | ConvertTo-Json -Compress
}
