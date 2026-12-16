import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch, Mock

spec = importlib.util.spec_from_file_location("identity", Path(__file__).parents[1] / "installer/eigind-id.py")
idp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(idp)


class LinkedTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.profile = dict(email='test@example.test', sub='123', issuer=idp.ISSUER,
                            tenant='alpha', uid=1001)
        for obj, attr, value in [
            (idp.os, 'fchown', Mock()),
            (idp, 'ROOT', root / 'profiles'), (idp, 'RUNTIME', root / 'runtime'),
            (idp.pwd, 'getpwnam', Mock(return_value=Mock(pw_uid=1001))),
            (idp, 'read_secret', Mock(return_value='test-input')),
            (idp, 'same_password', Mock(return_value=True)),
            (idp, 'local_is_yescrypt', Mock(return_value=True)),
            (idp, 'set_local', Mock()), (idp, 'Login', Mock())
        ]:
            m = patch.object(obj, attr, value)
            m.start()
            self.addCleanup(m.stop)
        self.login = idp.Login.return_value
        self.login.cookies = {}
        self.login.authenticate.return_value = (self.profile, 'session')
        self.login.authorize.return_value = (self.profile, 'renewed')
        self.path = idp.binding('tester')
        idp.write(self.path, self.profile)

    def unlock_peer(self, uid=1001, name='tester'):
        peer = Mock()
        peer.getsockopt.return_value = idp.struct.pack('iII', 1234, uid, 100)
        with patch.object(idp.pwd, 'getpwuid', return_value=Mock(pw_name=name)), \
                patch.object(idp.time, 'sleep'):
            idp.unlock(peer)
        return peer

    def test_own_uid_unlock_has_no_session_handoff(self):
        self.unlock_peer().sendall.assert_called_once_with(b'done\n')
        self.login.close.assert_called_once_with('session')
        self.assertFalse((idp.RUNTIME / '1001').exists())

    def test_peer_must_own_binding(self):
        for uid in (0, 999, 1002):
            with self.assertRaises(idp.Denied):
                self.unlock_peer(uid)
        with self.assertRaises(idp.Denied):
            self.unlock_peer(name='missing')
        self.login.authenticate.assert_not_called()

    def test_unlock_does_not_accept_stale_offline_password(self):
        self.login.authenticate.side_effect = idp.Offline()
        self.unlock_peer().sendall.assert_called_once_with(b'done\n')
        idp.write(self.path, dict(self.profile, stale=True))
        with self.assertRaises(idp.Denied):
            self.unlock_peer()

    def test_unlock_rejects_online_failure(self):
        self.login.authenticate.side_effect = idp.Denied(idp.WRONG_PASSWORD)
        with self.assertRaises(idp.Denied):
            self.unlock_peer()
        self.assertTrue(json.loads(self.path.read_text())['stale'])

    def test_passing_failures_do_not_make_the_password_stale(self):
        # Rate limits, locks, server errors and wrong MFA codes are not a wrong password.
        for reason in ('Credentials or MFA rejected', 'Sign-in failed', 'Connection interrupted'):
            self.login.authenticate.side_effect = idp.Denied(reason)
            with self.assertRaises(idp.Denied):
                idp.linked('tester', 'auth')
            self.assertNotIn('stale', json.loads(self.path.read_text()))
        self.login.authenticate.side_effect = idp.Offline()
        idp.linked('tester', 'auth')

    def test_offline_no_expiry(self):
        self.login.authenticate.side_effect = idp.Offline()
        with patch.object(idp.time, 'time', return_value=9999999999):
            idp.linked('tester', 'desktop')
        self.assertFalse((idp.RUNTIME / '1001').exists())
        idp.same_password.return_value = False
        with self.assertRaises(idp.Denied):
            idp.linked('tester', 'auth')

    def test_online_rejection_is_final(self):
        self.login.authenticate.side_effect = idp.Denied(idp.WRONG_PASSWORD)
        with self.assertRaises(idp.Denied):
            idp.linked('tester', 'auth')
        self.login.authenticate.side_effect = idp.Offline()
        with self.assertRaises(idp.Denied):
            idp.linked('tester', 'auth')

    def test_remote_password_update(self):
        idp.same_password.return_value = False
        idp.linked('tester', 'desktop')
        idp.set_local.assert_called_once_with('tester', 'test-input')
        self.assertNotIn('test-input', self.path.read_text())
        self.assertNotIn('session', self.path.read_text())

    def test_old_verifier_is_rehashed_after_online_login(self):
        idp.local_is_yescrypt.return_value = False
        idp.linked('tester', 'auth')
        idp.set_local.assert_called_once_with('tester', 'test-input')
        self.assertNotIn('stale', json.loads(self.path.read_text()))
        idp.set_local.reset_mock()
        idp.local_is_yescrypt.return_value = True
        idp.linked('tester', 'auth')
        idp.set_local.assert_not_called()

    def test_other_account_denied(self):
        for field in ('sub', 'issuer', 'tenant'):
            self.login.authenticate.return_value = (dict(self.profile, **{field: 'other'}), 'x')
            with self.assertRaises(idp.Denied):
                idp.linked('tester', 'auth')
        idp.set_local.assert_not_called()

    def test_password_change_order(self):
        calls = []
        idp.read_secret.side_effect = ['prior', 'replacement']
        self.login.change.side_effect = lambda *args: calls.append(('cloud', *args))
        idp.set_local.side_effect = lambda *args: calls.append(('local', *args))
        idp.linked('tester', 'change')
        self.assertEqual(calls, [('cloud', 'prior', 'replacement'), ('local', 'tester', 'replacement')])
        self.assertNotIn('replacement', self.path.read_text())

    def test_interrupted_change(self):
        idp.read_secret.side_effect = ['prior', 'replacement']
        self.login.change.side_effect = TimeoutError()
        with self.assertRaises(TimeoutError):
            idp.linked('tester', 'change')
        self.assertTrue(json.loads(self.path.read_text())['stale'])
        idp.set_local.assert_not_called()




class AuthorizationTest(unittest.TestCase):
    def test_state_and_callback_are_mandatory(self):
        for location in (idp.CALLBACK + '?state=wrong&code=test',
                         'https://elsewhere.invalid/?state=x&code=test'):
            login = idp.Login()
            login.request = Mock(return_value=(303, location, b''))
            login.token = Mock()
            with self.assertRaises(idp.Denied):
                login.authorize('test@example.test')
            login.token.assert_not_called()

    def test_certificate_error_cannot_select_offline(self):
        login = idp.Login()
        login.conn = Mock()
        login.conn.request.side_effect = idp.ssl.SSLCertVerificationError()
        with self.assertRaises(idp.Denied):
            login.authenticate('test@example.test', 'fixture')

    def test_only_the_wrong_password_answer_is_a_wrong_password(self):
        cases = [('/login?e=invalid', idp.WRONG_PASSWORD),
                 ('/login?e=limited', 'Credentials or MFA rejected'),
                 ('/login?e=locked', 'Credentials or MFA rejected'),
                 ('', 'Credentials or MFA rejected')]
        for location, reason in cases:
            login = idp.Login()
            login.cookies = {'eigind_csrf': 'test'}
            status = 500 if not location else 303
            login.request = Mock(side_effect=[(200, '', b''), (status, location, b'')])
            with self.assertRaises(idp.Denied) as caught:
                login.authenticate('test@example.test', 'fixture')
            self.assertEqual(str(caught.exception), reason, location)

    def test_mfa_is_required(self):
        login = idp.Login()
        login.cookies = {'eigind_csrf': 'test'}
        login.request = Mock(side_effect=[(200, '', b''), (303, '/mfa', b'')])
        with self.assertRaises(idp.NeedCode):
            login.authenticate('test@example.test', 'fixture')


if __name__ == '__main__':
    unittest.main()
