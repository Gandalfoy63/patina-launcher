-- Which local download carries out which remote install from the Depot,
-- so each is queued once and its progress reported back.
CREATE TABLE remote_install_downloads (
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    remote_id INTEGER NOT NULL,
    download_id INTEGER NOT NULL,
    PRIMARY KEY (profile_id, remote_id)
);
