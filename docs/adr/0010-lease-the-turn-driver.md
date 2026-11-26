# Lease the Turn Driver, not the Thread audience

A Thread can have many Viewers but only one Driver. The Driver acquires the lease when it starts, steers, or interrupts a Turn; the lease is released when the Turn ends. Heartbeats occur every 30 seconds, and a disconnected lease becomes manually takeover-able after 90 seconds. Approval requests may be answered by any authenticated Device because approvals are not turn-driving input. We rejected a whole-Thread hard lock and last-writer-wins because the former blocks oversight and the latter permits conflicting control.
