CREATE TABLE `hosts` (
	`id` text PRIMARY KEY NOT NULL,
	`name` text NOT NULL,
	`public_key` text,
	`status` text NOT NULL,
	`platform` text,
	`agent_version` text,
	`capabilities_json` text DEFAULT '[]' NOT NULL,
	`pending_code_hash` text,
	`enrollment_expires_at` integer,
	`enrolled_at` integer,
	`last_seen_at` integer
);
--> statement-breakpoint
CREATE TABLE `leases` (
	`host_id` text NOT NULL,
	`thread_id` text NOT NULL,
	`connection_id` text NOT NULL,
	`device_label` text NOT NULL,
	`acquired_at` integer NOT NULL,
	`heartbeat_at` integer NOT NULL,
	`stale_at` integer NOT NULL,
	`turn_id` text,
	PRIMARY KEY(`host_id`, `thread_id`)
);
--> statement-breakpoint
CREATE TABLE `owner` (
	`id` integer PRIMARY KEY NOT NULL,
	`password_hash` text NOT NULL,
	`created_at` integer NOT NULL,
	`updated_at` integer NOT NULL
);
--> statement-breakpoint
CREATE TABLE `sessions` (
	`id` text PRIMARY KEY NOT NULL,
	`token_hash` text NOT NULL,
	`created_at` integer NOT NULL,
	`last_seen_at` integer NOT NULL,
	`expires_at` integer NOT NULL,
	`revoked_at` integer
);
--> statement-breakpoint
CREATE UNIQUE INDEX `sessions_token_hash_unique` ON `sessions` (`token_hash`);--> statement-breakpoint
CREATE TABLE `settings` (
	`key` text PRIMARY KEY NOT NULL,
	`value` text NOT NULL
);
--> statement-breakpoint
CREATE TABLE `thread_summaries` (
	`host_id` text NOT NULL,
	`thread_id` text NOT NULL,
	`project_id` text,
	`title` text NOT NULL,
	`preview` text DEFAULT '' NOT NULL,
	`status` text NOT NULL,
	`updated_at` integer NOT NULL,
	`cached_at` integer NOT NULL,
	PRIMARY KEY(`host_id`, `thread_id`),
	FOREIGN KEY (`host_id`) REFERENCES `hosts`(`id`) ON UPDATE no action ON DELETE cascade
);
