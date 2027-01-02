# 9. A source knows its instance by Google's own name, and that decides about the password

Proposed, 2027-01-02.

**Situation.** Until now another host, port or role is another login, and the password is forgotten, so that it never reaches a server it was not given for (SRC-2). An instance of AlloyDB or Cloud SQL can get a new address and stay the same instance. With Google's proxy (G2), its "host" is a socket in a folder that is new at each start. Under the old rule the human would type the password again each time, for the same server.

**Decision.** A PostgreSQL source may carry an `InstanceLink`: Google's full name of the instance, an id that tells it from a later one with the same name, the way it is reached, and the certificate that Google's list gives.

- **The id** is AlloyDB's `uid`. Cloud SQL has none, so the time of its creation takes its place. Without an id, nothing is the same instance.
- **Two configs are the same login** if the role is the same, and either host and port are the same, or the instance with its id is the same and *both* addresses were named by Google. The same rule, with the database in the place of the role, says whether it is the same database: mode, masks and allowed tables for agents hold on to that.
- **Only one command brings an address named by Google:** `FollowInstances`, which comes from "Look again" and needs the human's tick. `ChangeSource` with another host or port always counts as typed by hand, whatever the form sends. So does a proxy that the human runs, and then the password is forgotten as before. `core` decides this, not the form.
- **Facts about the instance are not in the source:** whether it is a replica, gone, and when somebody looked. They stand in a memory of looks, one for each project, and may be lost without harm.

- **The entry in the keychain names host, port and role (T218), and never the instance.** So the password has to be taken along, with what the trait `SourceStore` already has: one errand of the source in `runtime/src/passwords/keychain.rs` reads it for the old login and stores it for the new one, which replaces the entry in one step. It stands in the same queue as all others, so whoever connects afterwards finds it.
  - *Before or after the record of the source* makes no difference. As long as the two name different addresses, nobody gets the password and Tandem asks once. So an end of the app in between, or a keychain that refuses, costs one question and nothing else.
  - *Only the command that Google's answer leads to does this.* It names both logins. Nothing else may read for one login and store for another.
  - *The entry is compared with `SourceConfig::password_login`,* which has no instance, and not with `is_same_login`: an old address can belong to somebody else tomorrow, and an older copy of our file still names it.
  - *Open for G2:* the folder of a socket is new at each start, and storing the password each time would be wrong. That entry has to name the instance in the place of the folder, as a field of its own. This version hands out no entry with a field that it does not know, so an older Tandem only asks.

**Rejected.**
- *Forget the password at every new address.* The rule of SRC-2, strict and simple. But the human then types the same password for the same server, and learns to do so without reading.
- *Compare the name alone.* A deleted instance that was made again under its name belongs to somebody else's data, and would get the password.
- *Ask Google for the address before each connection.* One to two seconds and a login that may have expired, before every first run. And an address could change under the human without a word.
- *Recognise the server by its certificate.* It can be replaced, many instances can share an authority, and AlloyDB's list has none.
- *A table of instances beside the sources.* Two places for one truth, and a source could be read without the half that its safety needs.

**Cost.** For these sources we trust what gcloud answers. Whoever controls that answer, or the program that we take for gcloud, can name an address that gets the password, after the human has ticked it. The certificate is checked as before, but with "Encrypted only", which AlloyDB may need, nothing else proves the server. So the line shows the old and the new address.

**Changes our mind.** An AlloyDB list with an authority for each instance: then a new address should only keep the password if the certificate fits. Or a report that the time of creation in Cloud SQL changes, for example after a restore: then the password is asked for more often, which is safe, but the id has to be another one.
