# 2025-01-04 12:00:00 by RouterOS 7.18.2
# software id = EXAM-PLE4
#
# model = Example-Managed-AP
# serial number = <example>
/interface bridge
add name=br-cap
/interface wifi
# managed by CAPsMAN 02:00:00:00:00:01%br-cap, traffic processing on CAP
# mode: AP, SSID: ExampleWireless, channel: 5320/ax/eeeC/DI
set [ find default-name=wifi1 ] configuration.manager=capsman .mode=ap \
    disabled=no
# managed by CAPsMAN 02:00:00:00:00:01%br-cap, traffic processing on CAP
# mode: AP, SSID: ExampleWireless, channel: 2467/ax/eC
set [ find default-name=wifi2 ] configuration.manager=capsman .mode=ap \
    disabled=no
/interface vlan
add interface=br-cap name=management vlan-id=42
/interface bridge port
add bridge=br-cap interface=ether1
/interface bridge vlan
add bridge=br-cap tagged=br-cap,ether1 vlan-ids=42
add bridge=br-cap tagged=br-cap,ether1 vlan-ids=43
/interface wifi cap
set caps-man-addresses=10.42.0.1 caps-man-names="" \
    discovery-interfaces=br-cap enabled=yes
/ip dhcp-client
add interface=management
/system identity
set name="Example AP 2"
