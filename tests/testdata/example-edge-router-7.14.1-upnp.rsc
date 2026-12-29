# 2025-01-02 12:00:00 by RouterOS 7.14.1
# software id = EXAM-PLE2
#
# model = Example-Edge
# serial number = EXAMPLE0002
/interface bridge
add name=br-home
/interface list
add name=external
add name=internal
/interface list member
add interface=ether1 list=external
add interface=br-home list=internal
/ip pool
add name=home-pool ranges=10.50.0.100-10.50.0.200
/ip dhcp-server
add address-pool=home-pool interface=br-home name=home-dhcp
/port
set 0 name=serial0
/interface bridge port
add bridge=br-home comment=default interface=ether2
add bridge=br-home comment=default interface=ether3
add bridge=br-home comment=default interface=ether4
/ip address
add address=10.50.0.1/24 interface=br-home network=10.50.0.0
/ip dhcp-client
add interface=ether1
/ip firewall filter
add action=accept chain=input comment=\
    "example: accept established,related,untracked" connection-state=\
    established,related,untracked
add action=drop chain=input comment="example: drop invalid" connection-state=\
    invalid
add action=drop chain=input in-interface-list=!internal
/ip firewall nat
add action=masquerade chain=srcnat out-interface-list=external
/ip service
set www port=8080
/ip upnp
set enabled=yes
/ip upnp interfaces
add interface=ether1 type=external
add interface=br-home type=internal
/system identity
set name=example-edge
