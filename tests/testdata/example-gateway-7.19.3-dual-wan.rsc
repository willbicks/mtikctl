# 2025-01-03 12:00:00 by RouterOS 7.19.3
# software id = EXAM-PLE3
#
# model = Example-Gateway
# serial number = 
/interface bridge
add name=br-office
/interface ethernet
set [ find default-name=ether2 ] poe-out=off
/interface pppoe-client
add disabled=no interface=ether1 name=primary-pppoe user=example-user
/interface list
add name=external
add name=internal
/disk
set usb1 media-interface=br-office
/interface bridge port
add bridge=br-office comment=default interface=ether3
add bridge=br-office comment=default interface=ether4
/interface list member
add interface=primary-pppoe list=external
add interface=ether2 list=external
add interface=br-office list=internal
/ip address
add address=10.60.0.1/24 interface=br-office network=10.60.0.0
/ip dhcp-client
add add-default-route=no interface=ether2
/ip firewall filter
add action=accept chain=input comment=\
    "example: accept established,related,untracked" connection-state=\
    established,related,untracked
add action=drop chain=input in-interface-list=!internal
/ip firewall nat
add action=masquerade chain=srcnat out-interface-list=external
/ip route
add comment="Primary uplink" distance=1 dst-address=0.0.0.0/0 gateway=primary-pppoe
add comment="Backup uplink" distance=2 dst-address=0.0.0.0/0 gateway=10.61.0.1
/ipv6 firewall address-list
add address=::/128 comment="example: unspecified address" list=bad_ipv6
add address=::1/128 comment="example: loopback" list=bad_ipv6
add address=::ffff:0.0.0.0/96 comment="example: ipv4-mapped" list=bad_ipv6
add address=2001:db8::/32 comment="example: documentation " list=bad_ipv6
/ipv6 firewall filter
add action=accept chain=input comment=\
    "example: accept established,related,untracked" connection-state=\
    established,related,untracked
add action=accept chain=input comment="example: accept ICMPv6" protocol=\
    icmpv6
add action=drop chain=forward comment="example: drop bad source" \
    src-address-list=bad_ipv6
/system scheduler
add interval=1h name=maintenance on-event="/log info \"scheduled check\"" \
    policy=read,write start-time=03:00:00
/system identity
set name=example-gateway
