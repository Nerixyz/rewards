alter table spotify
    add queue_settings jsonb default '{}' not null;
