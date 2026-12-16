#!/usr/bin/python -I
"""EigindOS trusted sign-in helper. Passwords only arrive on private pipes."""
import base64
import contextlib
import ctypes
import fcntl
import hashlib
import hmac
import http.client
import http.cookies
import json
import os
from pathlib import Path
import pwd
import re
import resource
import secrets
import socket
import ssl
import struct
import subprocess
import sys
import tempfile
import time
from urllib.parse import urlencode, urlsplit, parse_qs

HOST = 'auth.olibuijr.com'
ISSUER = 'https://' + HOST
CLIENT = 'eigind-launcher'
CALLBACK = 'http://127.0.0.1:47851/callback'
APPS = ('eigind-drive-desktop', 'eigind-mail-desktop', 'eigind-office-desktop')
ROOT = Path('/var/lib/eigind-id')
RUNTIME = Path('/run/eigind-id')
# Eigind ID answered the password form with its wrong email or password redirect. Only this marks
# the offline password stale; anything else (rate limit, lock, server error) is a passing failure.
WRONG_PASSWORD = 'Credentials rejected'


def login_error(location):
    """The e= code of a redirect back to Eigind ID's /login page, or ''."""
    parts = urlsplit(location)
    if parts.path != '/login' or parts.netloc not in ('', HOST):
        return ''
    return parse_qs(parts.query).get('e', [''])[0]


class Denied(Exception):
    pass


class Offline(Exception):
    pass


class NeedCode(Exception):
    pass


def check(condition, reason='Sign-in failed'):
    if not condition:
        raise Denied(reason)


class Login:
    """Fresh first-party web login and code + PKCE. Never follow redirects."""
    def __init__(self):
        self.cookies = {}
        self.conn = http.client.HTTPSConnection(HOST, timeout=6, context=ssl.create_default_context())

    def request(self, path, data=None, bearer=None, probe=False):
        headers = {'User-Agent': 'EigindOS/1', 'Accept-Encoding': 'identity'}
        if self.cookies:
            headers['Cookie'] = '; '.join(k + '=' + v for k, v in self.cookies.items())
        if bearer:
            headers['Authorization'] = 'Bearer ' + bearer
        if data is not None:
            headers['Content-Type'] = 'application/x-www-form-urlencoded'
            headers['Origin'] = ISSUER
        try:
            self.conn.request('GET' if data is None else 'POST', path,
                              None if data is None else urlencode(data), headers)
            response = self.conn.getresponse()
            body = response.read(524289)
        except ssl.SSLError:
            raise Denied('TLS verification failed')
        except (socket.gaierror, TimeoutError, ConnectionError, OSError) as exc:
            if probe and (isinstance(exc, (socket.gaierror, TimeoutError, ConnectionError))
                          or exc.errno in (101, 113, 100)):
                raise Offline() from None
            raise Denied('Connection interrupted') from None
        check(len(body) <= 524288)
        for raw in response.headers.get_all('Set-Cookie', []):
            for name, morsel in http.cookies.SimpleCookie(raw).items():
                self.cookies[name] = morsel.value
        return response.status, response.getheader('Location', ''), body

    def form(self, path, **fields):
        return self.request(path, dict(fields, _csrf=self.cookies['eigind_csrf']))

    def authenticate(self, email, password, code=None):
        check(email and password and '\x00' not in password)
        check(self.request('/login', probe=True)[0] == 200)
        status, location, _ = self.form('/login', email=email, password=password, return_to='/account')
        if status in (302, 303) and login_error(location) == 'invalid':
            raise Denied(WRONG_PASSWORD)
        if location == '/mfa':
            if code is None:
                raise NeedCode()
            check(self.request('/mfa')[0] == 200)
            status, location, _ = self.form('/mfa', code=code())
        check(status == 200 and self.cookies.get('eigind_session'), 'Credentials or MFA rejected')
        return self.authorize(email)

    def authorize(self, email):
        verifier = secrets.token_urlsafe(48)
        state = secrets.token_urlsafe(32)
        challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).decode().rstrip('=')
        query = urlencode(dict(response_type='code', client_id=CLIENT, redirect_uri=CALLBACK,
                               scope='openid profile email offline_access groups', state=state,
                               code_challenge_method='S256', code_challenge=challenge))
        status, loc, _ = self.request('/authorize?' + query)
        check(status in (302, 303, 307) and loc.startswith(CALLBACK + '?'), 'Authorization required')
        params = parse_qs(urlsplit(loc).query)
        check(params.get('state') == [state] and len(params.get('code', [])) == 1)
        tokens = self.token(grant_type='authorization_code', code=params['code'][0],
                            redirect_uri=CALLBACK, code_verifier=verifier)
        status, _, body = self.request('/userinfo', bearer=tokens['access_token'])
        check(status == 200)
        info = json.loads(body)
        check(info['email'].casefold() == email.casefold() and info['sub'] and info['tenant_id'])
        return dict(issuer=ISSUER, email=info['email'], sub=info['sub'], tenant=info['tenant_id'],
                    name=info.get('name') or email), tokens['refresh_token']

    def token(self, **fields):
        status, _, body = self.request('/token', dict(fields, client_id=CLIENT))
        check(status == 200, 'Token request rejected')
        return json.loads(body)

    def change(self, current, new):
        status, location, _ = self.form('/account/password', current=current, password=new, confirm=new)
        check(status in (302, 303) and location == '/account/password?n=changed', 'Change rejected')

    def close(self, revoke=None):
        with contextlib.suppress(Exception):
            if revoke:
                self.request('/revoke', dict(client_id=CLIENT, token=revoke))
        with contextlib.suppress(Exception):
            if self.cookies.get('eigind_session'):
                self.form('/logout')
        self.conn.close()


def verify_for_install():
    email, password, otp = json.load(sys.stdin)
    login = Login()
    token = None
    try:
        info, token = login.authenticate(email.strip(), password, (lambda: otp) if otp else None)
        print(json.dumps(info))
    finally:
        login.close(token)


def write(path, data, uid=0):
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, mode='w', delete=False) as f:
        json.dump(data, f)
        f.flush()
        os.fsync(f.fileno())
        os.fchown(f.fileno(), uid, -1)
    os.replace(f.name, path)


def binding(user):
    check(re.fullmatch('[a-z_][a-z0-9_-]{0,31}', user))
    return ROOT / user


def configure_pam():
    # Keep Arch's account checks, faillock and pam_unix in the authentication path.
    pam = Path('/etc/pam.d')
    auth = pam / 'system-auth'
    text = auth.read_text()
    if 'pam_eigind.so' not in text:
        anchor = '-auth      [success=2 default=ignore]  pam_systemd_home.so'
        change = '-password  [success=1 default=ignore]  pam_systemd_home.so'
        check(text.count(anchor) == text.count(change) == 1)
        # Failed verification jumps over homed and unix to Arch's authfail rule.
        check(re.search(r'^auth\s+\[success=1 default=bad\]\s+pam_unix\.so[^\n]*\n'
                        r'auth\s+\[default=die\]\s+pam_faillock\.so\s+authfail\b',
                        text.split(anchor)[1].lstrip(), re.M))
        text = text.replace(anchor, 'auth       [success=ok ignore=ignore default=2] pam_eigind.so\n' + anchor)
        text = text.replace(change, 'password   [success=2 ignore=ignore default=die] pam_eigind.so\n' + change)
        text += '\npassword   optional pam_gnome_keyring.so use_authtok\n'
        temp = pam / '.eigind-system-auth'
        temp.write_text(text)
        temp.chmod(0o644)
        temp.replace(auth)
    for service in ('login', 'greetd'):
        path = pam / service
        if 'pam_gnome_keyring.so' not in path.read_text():
            with path.open('a') as f:
                f.write('\nauth optional pam_gnome_keyring.so\nsession optional pam_gnome_keyring.so auto_start\n')


def enroll(user, profile):
    account = pwd.getpwnam(user)
    check(account.pw_uid >= 1000 and profile['issuer'] == ISSUER and profile['sub'] and profile['tenant'])
    path = binding(user)
    check(not path.exists())
    configure_pam()
    write(path, dict(profile, uid=account.pw_uid))
    ROOT.chmod(0o711)
    # SSH public key access remains available. Never issue desktop sessions remotely.
    Path('/etc/ssh/sshd_config.d').mkdir(exist_ok=True)
    Path('/etc/ssh/sshd_config.d/60-eigind-' + user + '.conf').write_text(
        f'Match User {user}\n    AuthenticationMethods publickey\nMatch all\n')


def local_hash(user):
    return next(line for line in Path('/etc/shadow').read_text().splitlines()
                if line.startswith(user + ':')).split(':')[1]


def local_is_yescrypt(user):
    return local_hash(user).startswith('$y$')


def same_password(user, password):
    shadow = local_hash(user)
    check(shadow.startswith('$'), 'Local account locked')
    crypt = ctypes.CDLL('libcrypt.so.2').crypt
    crypt.restype = ctypes.c_char_p
    return hmac.compare_digest(crypt(password.encode(), shadow.encode()) or b'', shadow.encode())


def set_local(user, password):
    lib = ctypes.CDLL('libcrypt.so.2')
    lib.crypt_gensalt.restype = lib.crypt.restype = ctypes.c_char_p
    salt = lib.crypt_gensalt(b'$y$', 0, secrets.token_bytes(32), 32)
    check(salt)
    hashed = lib.crypt(password.encode(), salt)
    check(hashed and hashed.startswith(b'$y$'))
    subprocess.run(['/usr/bin/chpasswd', '-e'], input=user.encode() + b':' + hashed + b'\n',
                   check=True, timeout=10)


def read_secret():
    data = sys.stdin.buffer.readline(2048)
    check(data.endswith(b'\n') and b'\x00' not in data)
    return data[:-1].decode()


def mfa():
    print('code', flush=True)
    return read_secret()


def linked(user, action):
    path = binding(user)
    password = read_secret()
    new = read_secret() if action == 'change' else None
    RUNTIME.mkdir(mode=0o711, exist_ok=True)
    with (ROOT / ('.' + user + '.lock')).open('w') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        profile = json.loads(path.read_text())
        uid = pwd.getpwnam(user).pw_uid
        check(profile['uid'] == uid and uid >= 1000)
        local = same_password(user, password)
        login = Login()
        refresh = None
        try:
            try:
                account, refresh = login.authenticate(profile['email'], password, mfa)
            except Offline:
                check(action != 'change' and local and not profile.get('stale'))
                return
            except Denied as exc:
                # Only Eigind ID's explicit wrong password answer makes the offline password stale.
                if local and str(exc) == WRONG_PASSWORD:
                    write(path, dict(profile, stale=True))
                raise
            check(all(account[key] == profile[key] for key in ('sub', 'issuer', 'tenant')))
            if new is not None:
                check(local and new and new != password)
                write(path, dict(profile, stale=True))
                login.change(password, new)
                set_local(user, new)
                write(path, dict(account, uid=uid))
                account, refresh = login.authorize(account['email'])
            else:
                if not local:
                    write(path, dict(profile, stale=True))
                    set_local(user, password)
                elif not local_is_yescrypt(user):
                    # The installer wrote a sha512-crypt verifier: store it as yescrypt now that
                    # Eigind ID confirmed the password. Not being able to is no reason to refuse.
                    with contextlib.suppress(Exception):
                        set_local(user, password)
                if not local or profile.get('stale'):
                    write(path, dict(account, uid=uid))
            if action in ('desktop', 'change'):
                RUNTIME.chmod(0o711)
                write(RUNTIME / str(uid), dict(token=refresh, time=time.monotonic(),
                                               sub=account['sub'], tenant=account['tenant']), uid)
                refresh = None
        finally:
            login.close(refresh)


def unlock(peer):
    # The kernel identifies the local caller. There is deliberately no username,
    # action, password change or desktop-token request in this protocol.
    creds = peer.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, struct.calcsize('iII'))
    _, uid, _ = struct.unpack('iII', creds)
    check(uid >= 1000)
    user = pwd.getpwuid(uid).pw_name
    check(pwd.getpwnam(user).pw_uid == uid and binding(user).is_file())
    try:
        linked(user, 'auth')
    except Exception:
        time.sleep(2)
        raise
    peer.sendall(b'done\n')


def secret(client, value=None):
    args = ['lookup'] if value is None else ['store', '--label', 'Eigind ID (' + client + ')']
    result = subprocess.run(['/usr/bin/secret-tool', *args, 'service', 'eigind-id', 'client', client],
                            input=value, capture_output=True, text=True, timeout=12)
    if value is None and result.returncode == 1 and not result.stderr:
        return ''
    check(result.returncode == 0, 'Keyring unavailable')
    return result.stdout.strip()


def desktop():
    # One consumer per uid. Never fall back to a plaintext token file in the home directory.
    state = Path.home() / '.local/state/eigind-id'
    state.mkdir(mode=0o700, parents=True, exist_ok=True)
    with (state / 'session.lock').open('w') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        handoff = RUNTIME / str(os.getuid())
        if not handoff.exists():
            return
        with handoff.open('r+') as f:
            payload = f.read()
            if not payload:
                return
            pending = json.loads(payload)
            if not 0 <= time.monotonic() - pending['time'] < 180:
                f.truncate(0)
                return
            managed = state / 'managed.json'
            previous = json.loads(managed.read_text()) if managed.exists() else {}
            identity = [pending['sub'], pending['tenant']]
            check(previous.get('identity', identity) == identity)
            previous['identity'] = identity
            login = Login()
            try:
                for client in (CLIENT, *APPS):
                    current = secret(client)
                    if not current and previous.get(client):
                        # The person explicitly signed out. Respect the empty store.
                        if client == CLIENT:
                            break
                        continue
                    if current and not previous.get(client):
                        continue  # an independently signed-in account
                    token = pending['token']
                    if client != CLIENT:
                        try:
                            token = login.token(grant_type='urn:ietf:params:oauth:grant-type:token-exchange',
                                                subject_token=token, audience=client,
                                                subject_token_type='urn:ietf:params:oauth:token-type:refresh_token')['refresh_token']
                        except Denied:
                            continue
                    secret(client, token)
                    previous[client] = True
                    write(managed, previous, os.getuid())
                f.truncate(0)
            finally:
                login.close()


def main():
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    os.umask(0o077)
    action = sys.argv[1]
    if action == 'verify':
        verify_for_install()
    elif action == 'session':
        check(os.getuid() != 0)
        desktop()
    else:
        check(os.getuid() == 0)
        if action == 'unlock':
            with socket.socket(fileno=os.dup(0)) as peer:
                unlock(peer)
        elif action == 'enroll':
            enroll(sys.argv[2], json.load(sys.stdin))
        elif action in ('desktop', 'auth', 'change'):
            linked(sys.argv[2], action)
        else:
            raise Denied()


if __name__ == '__main__':
    try:
        main()
    except Offline:
        sys.exit(2)
    except NeedCode:
        sys.exit(3)
    except Exception as exc:
        # Do not log exception messages. They can include credentials or responses.
        print('Eigind ID:', type(exc).__name__, file=sys.stderr)
        sys.exit(1)
