#!/usr/bin/env python3
"""The WhatsApp bridge started by bridges/whatsapp, and the ordinary one of the same version, in
turn on the same login and database: each takes over from the other without a new login, and without a trace
in what it keeps. The login is made up, and nothing here can reach the internet.

    scripts/build-bridges.sh whatsapp          -> OURS
    PLAIN=1 scripts/build-bridges.sh whatsapp  -> ORDINARY   (LOCAL_INBOX_BIN says where to)
    tests/bridge-back.py OURS ORDINARY TUWUNEL

Takes about half a minute."""
import json, os, re, secrets, shutil, signal, socket, sqlite3, subprocess, sys, tempfile, time
import urllib.error, urllib.parse, urllib.request

ours, ordinary, tuwunel = (os.path.abspath(p) for p in sys.argv[1:4])
repo = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
top = os.path.realpath(tempfile.mkdtemp())
home = top + '/bridges/whatsapp'
ONLY_HERE = '(version 1)(allow default)(deny network-outbound)(allow network-outbound (remote ip "localhost:*"))(allow network-outbound (remote unix-socket))'
SECRET = 'made-up-' * 5
LOGIN, DEVICE = '491700000009', 12
ROOM = '!ben:inbox.localhost'
running = []


def port():
    with socket.socket() as s:
        s.bind(('127.0.0.1', 0))
        return s.getsockname()[1]


def http(how, url, body=None, token=None):
    """What came back: the number and the answer."""
    headers = {'Content-Type': 'application/json', **({'Authorization': 'Bearer ' + token} if token else {})}
    r = urllib.request.Request(url, method=how, data=None if body is None else json.dumps(body).encode(), headers=headers)
    try:
        with urllib.request.urlopen(r, timeout=40) as a:
            code, raw = a.status, a.read()
    except urllib.error.HTTPError as e:
        code, raw = e.code, e.read()
    return code, json.loads(raw) if raw.strip().startswith(b'{') else {}


def until(what, f, seconds=40):
    end = time.time() + seconds
    while time.time() < end:
        try:
            if x := f():
                return x
        except (OSError, KeyError):
            pass
        time.sleep(.1)
    sys.exit(f'FAIL never: {what}')


def check(ok, what):
    print('ok  ' if ok else 'FAIL', what)
    if not ok:
        sys.exit(1)


def start(*args, cwd=top):
    p = subprocess.Popen(['sandbox-exec', '-p', ONLY_HERE, *args], cwd=cwd, stdout=open(top + '/out', 'a'), stderr=subprocess.STDOUT)
    running.append(p)
    return p


def stop(p):
    p.send_signal(signal.SIGTERM)
    p.wait(30)
    running.remove(p)


server, there = port(), port()
hs, bridge = f'http://127.0.0.1:{server}', f'http://127.0.0.1:{there}/_matrix/provision/'


def asks(what, token=SECRET):
    return http('GET', f'{bridge}{what}{"&" if "?" in what else "?"}user_id=@owner:inbox.localhost', token=token)


def kept():
    """All the bridge keeps, without what changes with every start."""
    db = sqlite3.connect(f'file:{home}/bridge.db?mode=ro', uri=True)
    tables = [n for n, in db.execute("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")]
    return {'made of': db.execute('SELECT name, sql FROM sqlite_master ORDER BY name').fetchall(),
            **{t: sorted(map(repr, db.execute(f'SELECT * FROM "{t}"'))) for t in tables if t != 'kv_store'}}


def made_up_login():
    """As the bridge leaves it after a code was scanned, with keys that are none."""
    db = sqlite3.connect(home + '/bridge.db')
    row = lambda table, **v: db.execute(f'INSERT INTO "{table}" ({", ".join(v)}) VALUES ({", ".join("?" * len(v))})', list(v.values()))
    me = '', '@owner:inbox.localhost'  # the bridge calls itself nothing in its own tables
    db.execute('INSERT OR IGNORE INTO "user" (bridge_id, mxid) VALUES (?, ?)', me)
    row('user_login', bridge_id=me[0], user_mxid=me[1], id=LOGIN, remote_name='+' + LOGIN, metadata=json.dumps({'wa_device_id': DEVICE}))
    key = lambda n: secrets.token_bytes(n)
    row('whatsmeow_device', jid=f'{LOGIN}:{DEVICE}@s.whatsapp.net', registration_id=7, noise_key=key(32), identity_key=key(32), signed_pre_key=key(32), signed_pre_key_id=1,
        signed_pre_key_sig=key(64), adv_key=key(32), adv_details=key(32), adv_account_sig=key(64), adv_account_sig_key=key(32), adv_device_sig=key(64), push_name='Made Up')
    row('portal', bridge_id=me[0], id='491700000001@s.whatsapp.net', receiver=LOGIN, mxid=ROOM, other_user_id='491700000001', name='Ben Weber', topic='', avatar_id='', avatar_hash='',
        avatar_mxc='', name_set=1, avatar_set=1, topic_set=1, in_space=0, room_type='dm', metadata='{}')
    row('user_portal', bridge_id=me[0], user_mxid=me[1], login_id=LOGIN, portal_id='491700000001@s.whatsapp.net', portal_receiver=LOGIN, in_space=0, preferred=1)
    db.commit()
    db.close()


def runs(program):
    p = start(program, '-c', 'config.yaml', '-r', 'registration.yaml', cwd=home)
    until('the bridge answers', lambda: p.poll() is None and asks('v3/whoami')[0] == 200)
    return p


def logins():
    return [(l['id'], l['name']) for l in asks('v3/whoami')[1].get('logins') or []]


try:
    os.makedirs(home)
    os.makedirs(top + '/appservices')
    with open(top + '/registration-token', 'w') as f:
        f.write('made-up')
    values = {'DATA': top, 'SECRETS': top, 'LOGS': top, 'SERVER_PORT': str(server), 'PORT': str(there), 'NAME': 'whatsapp', 'BACKFILL': '50', 'PROVISIONING_SECRET': SECRET,
              'DOUBLEPUPPET_TOKEN': secrets.token_hex(20), 'DOUBLEPUPPET_HS_TOKEN': secrets.token_hex(20), 'DOUBLEPUPPET_LOCALPART': 'puppets'}
    filled = lambda name: re.sub(r'@([A-Z_]+)@', lambda m: values.get(m[1], m[0]), open(f'{repo}/config/{name}').read())
    for name, text in {'tuwunel.toml': filled('tuwunel.toml.in'), 'appservices/doublepuppet.yaml': filled('doublepuppet.yaml.in'),
                       'bridges/whatsapp/config.yaml': filled('network-whatsapp.yaml') + filled('bridge-common.yaml.in')}.items():
        with open(f'{top}/{name}', 'w') as f:
            f.write(text)
    subprocess.run([ordinary, '-g', '-c', 'config.yaml', '-r', 'registration.yaml'], cwd=home, check=True, stdout=subprocess.DEVNULL)
    shutil.copy(home + '/registration.yaml', top + '/appservices/whatsapp.yaml')
    start(tuwunel, '-c', top + '/tuwunel.toml')
    until('the server answers', lambda: http('GET', hs + '/_matrix/client/versions')[0] == 200)
    who = {'username': 'owner', 'password': 'made up'}
    session = http('POST', hs + '/_matrix/client/v3/register', who)[1]['session']
    http('POST', hs + '/_matrix/client/v3/register', {**who, 'auth': {'type': 'm.login.registration_token', 'token': 'made-up', 'session': session}})

    p = runs(ordinary)
    until('it has made its tables', lambda: {'whatsmeow_device', 'user_login', 'portal', 'user_portal'} <= set(kept()))  # it answers before that
    stop(p)
    made_up_login()
    me = [(LOGIN, '+' + LOGIN)]
    person = 'corvy/person/' + urllib.parse.quote(ROOM, safe='')

    p = runs(ordinary)
    check(logins() == me, 'the ordinary bridge has the login')
    check(asks(person)[0] == 404, 'and knows nothing of ours')
    stop(p)
    before = kept()

    p = runs(ours)
    check(logins() == me, 'ours takes over: the same login')
    # Without the internet nobody is connected. What it answers then: bridges/whatsapp/person_test.go.
    until('ours answers', lambda: asks(person)[0] != 404)  # a moment after the rest
    code, said = asks(person + '?after=-1')
    check(code == 403 and 'not logged in' in said['error'], 'it is asked about the person in a chat, and has no connection to ask WhatsApp')
    check(asks('corvy/person/' + urllib.parse.quote('!nobody:inbox.localhost'))[1].get('error') == 'There is no such chat', 'it knows which chats there are')
    check(asks(person, 'another secret')[0] in (401, 403), 'and says nothing to somebody without the secret')
    stop(p)
    with open(top + '/whatsapp.log') as f:
        log = f.read()
    check('v3/whoami' in log and 'corvy/person' not in log, 'its log has what the bridge was asked, and not about whom ours was')
    after = kept()
    changed = [t for t in {**before, **after} if before.get(t) != after.get(t)]
    check(not changed, 'its database is as it was' + ''.join(', but not ' + t for t in changed))

    p = runs(ordinary)
    check(logins() == me, 'back to the ordinary one: the same login')
    check(asks(person)[0] == 404, 'and it is the ordinary one')
    stop(p)
    check(kept() == before, 'and its database still is as it was')
    print('ready')
finally:
    for p in running[::-1]:
        p.terminate()
    for p in running:
        p.wait(30)
    if os.environ.get('KEEP'):
        print(top)
    else:
        shutil.rmtree(top)
