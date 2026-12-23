-- Groups are gone: their notifications lead nowhere.
DELETE FROM notifications
WHERE json_extract(payload, '$.kind') IN ('group_message', 'group_invite', 'event_reminder');
