# Keep operations state outside the Gateway

The Operations App must remain usable when the Gateway is down, and Thread content must remain Host-owned. The Service Supervisor will keep its Service Definitions, Desired State, Service Events, Audit Entries, and Log Excerpts in its own LocalAppData SQLite database, with no direct reads or writes to the Gateway database and no management API exposed by the Gateway. We rejected sharing the Gateway database because it would couple operations availability to the service being managed and weaken the existing data boundary.
