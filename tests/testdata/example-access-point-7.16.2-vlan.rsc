# 2025-01-01 12:00:00 by RouterOS 7.16.2
# software id = EXAM-PLE1
#
# model = Example-AP
# serial number = EXAMPLE0001
/interface bridge
add name=br-access vlan-filtering=yes
/interface wireless
# managed by CAPsMAN
set [ find default-name=wlan1 ] ssid=ExampleAccess
# managed by CAPsMAN
set [ find default-name=wlan2 ] ssid=ExampleAccess
set [ find default-name=wlan3 ] ssid=ExampleAccess
/interface vlan
add interface=br-access name=management vlan-id=42
/interface wireless security-profiles
set [ find default=yes ] supplicant-identity=ExampleAccess
/interface bridge port
add bridge=br-access interface=ether1
add bridge=br-access interface=ether2 pvid=23
/interface bridge vlan
add bridge=br-access tagged=br-access,ether1 vlan-ids=42
add bridge=br-access tagged=ether1 untagged=ether2 vlan-ids=23
/interface wireless cap
# 
set bridge=*7 caps-man-addresses=10.42.0.1 enabled=yes interfaces=\
    wlan1,wlan2
/ip address
add address=10.42.0.2/24 interface=management network=10.42.0.0
/ip service
set telnet disabled=yes
/system identity
set name=example-access
