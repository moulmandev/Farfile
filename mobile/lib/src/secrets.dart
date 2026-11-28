// The pairing code, kept in the system's secure storage (the Keychain on
// iOS, a Keystore-backed store on Android): it holds the key of the
// synchronisation and the credentials of the store.

import 'package:flutter_secure_storage/flutter_secure_storage.dart';

abstract class SecretStore {
  Future<String?> readCode();
  Future<void> writeCode(String code);
  Future<void> deleteCode();
}

class SecureSecretStore implements SecretStore {
  const SecureSecretStore();

  static const _key = 'pairing_code';

  // Readable once the phone was unlocked after starting: the background
  // checks of iOS run while it is locked.
  static const _storage = FlutterSecureStorage(
    iOptions: IOSOptions(accessibility: KeychainAccessibility.first_unlock),
  );

  @override
  Future<String?> readCode() => _storage.read(key: _key);

  @override
  Future<void> writeCode(String code) => _storage.write(key: _key, value: code);

  @override
  Future<void> deleteCode() => _storage.delete(key: _key);
}

/// For tests.
class MemorySecretStore implements SecretStore {
  MemorySecretStore([this.code]);

  String? code;

  @override
  Future<String?> readCode() async => code;

  @override
  Future<void> writeCode(String code) async => this.code = code;

  @override
  Future<void> deleteCode() async => code = null;
}
