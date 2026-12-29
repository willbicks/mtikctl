# 2025-01-05 12:00:00 by RouterOS 7.12.1
# software id = 
#
/interface bridge
add name=br-core vlan-filtering=yes
/interface ethernet
set [ find default-name=ether1 ] name=ether1-uplink
/interface vlan
add interface=br-core name=staff vlan-id=51
add interface=br-core name=guest vlan-id=52
/interface vrrp
add interface=staff name=staff-vrrp priority=200 vrid=51
add interface=guest name=guest-vrrp priority=200 vrid=52
/disk
set slot1 slot=slot1 type=hardware
set slot2 slot=slot2 type=hardware
set slot3 slot=slot3 type=hardware
/port
set 0 name=serial0
/interface bridge port
add bridge=br-core interface=ether2
/interface bridge vlan
add bridge=br-core tagged=br-core,ether2 vlan-ids=51
add bridge=br-core tagged=br-core,ether2 vlan-ids=52
/ip pool
add name=staff-pool ranges=10.51.0.100-10.51.0.200
add name=guest-pool ranges=10.52.0.100-10.52.0.200
/ip dhcp-server
add address-pool=staff-pool interface=staff-vrrp name=staff-dhcp
add address-pool=guest-pool interface=guest-vrrp name=guest-dhcp
/ip address
add address=10.51.0.2/24 interface=staff network=10.51.0.0
add address=10.52.0.2/24 interface=guest network=10.52.0.0
add address=10.51.0.1 interface=staff-vrrp
add address=10.52.0.1 interface=guest-vrrp
/system scheduler
add interval=15s name=example-schedule on-event=example-check policy=\
    ftp,reboot,read,write,policy,test,password,sniff,sensitive,romon \
    start-date=2025-01-05 start-time=12:00:00
/system script
add dont-require-permissions=no name=example-check owner=admin policy=\
    ftp,reboot,read,write,policy,test,password,sniff,sensitive,romon source=":\
    if ([/ping 192.0.2.1 count=3]=0) do={\r\
    \n    /interface disable [find name=\"br-core\"]\r\
    \n} else={\r\
    \n    /interface enable [find name=\"br-core\"]\r\
    \n}\r\
    \n"
/system identity
set name=example-redundant
