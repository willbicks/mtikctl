# 2025-01-06 12:00:00 by RouterOS 7.15
# software id = EXAM-PLE6
#
# model = Example-VPN
/interface bridge
add name=br-local
/interface ethernet
set [ find default-name=ether1 ] comment=Primary-Uplink name=\
    ether1-primary
/interface wireless security-profiles
set [ find default=yes ] supplicant-identity=ExampleVPN
/interface pppoe-client
add disabled=no interface=ether1-primary name=isp-primary user=example-primary
add disabled=no interface=ether2 name=isp-backup user=example-backup
/interface wireguard
add listen-port=51820 mtu=1420 name=wg-example
/interface wireguard peers
add allowed-address=10.70.1.0/24,10.70.2.0/24 interface=wg-example \
    name=example-peer persistent-keepalive=25s private-key=\
    "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=" public-key=\
    "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE="
/ip hotspot profile
set [ find default=yes ] login-by=mac,cookie,http-chap
add dns-name=wifi.example.net hotspot-address=10.70.0.1 \
    login-by=mac,cookie,http-chap name="Example Hotspot"
/routing table
add disabled=no fib name=primary-route
add disabled=no fib name=backup-route
/ip neighbor discovery-settings
set discover-interface-list=none protocol=""
/ip address
add address=10.70.0.1/24 interface=br-local network=10.70.0.0
add address=10.71.0.1/24 interface=wg-example network=10.71.0.0
/ip firewall filter
add action=accept chain=input dst-port=51820 protocol=udp
add action=accept chain=forward dst-address=10.70.0.0/24 \
    src-address=10.70.1.0/24
/ip firewall mangle
add action=mark-connection chain=prerouting connection-mark=no-mark \
    connection-state=new dst-address-type=!local in-interface=br-local \
    new-connection-mark=primary-conn passthrough=yes \
    per-connection-classifier=src-address-and-port:2/0
add action=mark-routing chain=prerouting connection-mark=primary-conn \
    new-routing-mark=primary-route passthrough=yes
/ip firewall nat
add action=masquerade chain=srcnat out-interface=isp-primary
add action=masquerade chain=srcnat out-interface=isp-backup
/ip route
add distance=1 dst-address=0.0.0.0/0 gateway=isp-primary
add distance=2 dst-address=0.0.0.0/0 gateway=isp-backup
add dst-address=10.70.1.0/24 gateway=wg-example
/system identity
set name=example-vpn
