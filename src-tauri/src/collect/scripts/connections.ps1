$names = @{}
Get-Process | ForEach-Object { $names[[int]$_.Id] = [string]$_.ProcessName }
$stateMap = @{ 1 = 'closed'; 2 = 'listening'; 3 = 'syn_sent'; 4 = 'syn_received'; 5 = 'established'; 6 = 'fin_wait1'; 7 = 'fin_wait2'; 8 = 'close_wait'; 9 = 'closing'; 10 = 'last_ack'; 11 = 'time_wait'; 12 = 'delete_tcb'; 100 = 'bound' }
$tcp = @(Read-Part 'tcp_connections' {
    Get-NetTCPConnection | Where-Object { (Get-Raw $_ 'State') -ne 100 } | ForEach-Object {
        [pscustomobject]@{
            state = Get-Mapped (Get-Raw $_ 'State') $stateMap
            local_address = [string]$_.LocalAddress
            local_port = [int]$_.LocalPort
            remote_address = [string]$_.RemoteAddress
            remote_port = [int]$_.RemotePort
            process_name = $names[[int]$_.OwningProcess]
            process_id = [int]$_.OwningProcess
        }
    } | Sort-Object state, local_port
})
$udp = @(Read-Part 'udp_endpoints' {
    Get-NetUDPEndpoint | ForEach-Object {
        [pscustomobject]@{
            local_address = [string]$_.LocalAddress
            local_port = [int]$_.LocalPort
            process_name = $names[[int]$_.OwningProcess]
            process_id = [int]$_.OwningProcess
        }
    } | Sort-Object local_port
})
$neighbors = @(Read-Part 'neighbors' {
    Get-NetNeighbor | Where-Object { (Get-Raw $_ 'State') -notin 0, 1 -and $_.LinkLayerAddress } | ForEach-Object {
        [pscustomobject]@{
            ip_address = [string]$_.IPAddress
            mac_address = [string]$_.LinkLayerAddress
            state = Get-Mapped (Get-Raw $_ 'State') @{ 2 = 'probe'; 3 = 'delay'; 4 = 'stale'; 5 = 'reachable'; 6 = 'permanent' }
            interface = [string]$_.InterfaceAlias
        }
    }
})
$routes = @(Read-Part 'routes' {
    Get-NetRoute | ForEach-Object {
        [pscustomobject]@{
            destination_address = [string]$_.DestinationPrefix
            next_hop_address = [string]$_.NextHop
            route_metric = [int]$_.RouteMetric
            interface = [string]$_.InterfaceAlias
        }
    }
})
Write-Section ([pscustomobject]@{
    tcp_connections = $tcp
    udp_endpoints = $udp
    neighbors = $neighbors
    routes = $routes
})
