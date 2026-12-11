"""Signs release installers for the in-app updater (Ed25519).

  python tools/sign_update.py keygen            # once: prints the public key, writes secrets/update_private.key
  python tools/sign_update.py sign <file>       # writes <file>.sig (base64 signature)

`sign` reads the private key from the UPDATE_SIGNING_KEY environment variable (CI)
or from secrets/update_private.key (local). Needs `cryptography`.
"""
import base64
import os
import sys

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
KEY_FILE = os.path.join(ROOT, "secrets", "update_private.key")
PUB_FILE = os.path.join(ROOT, "assets", "update_pubkey.txt")


def raw_private(key):
    return key.private_bytes(serialization.Encoding.Raw, serialization.PrivateFormat.Raw, serialization.NoEncryption())


def raw_public(key):
    return key.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)


def keygen():
    if os.path.exists(KEY_FILE):
        sys.exit("secrets/update_private.key exists already: refusing to overwrite it")
    key = Ed25519PrivateKey.generate()
    os.makedirs(os.path.dirname(KEY_FILE), exist_ok=True)
    with open(KEY_FILE, "w") as f:
        f.write(base64.b64encode(raw_private(key)).decode())
    with open(PUB_FILE, "w") as f:
        f.write(base64.b64encode(raw_public(key)).decode())
    print("public key written to assets/update_pubkey.txt")
    print("add the content of secrets/update_private.key as the GitHub secret UPDATE_SIGNING_KEY")


def sign(path):
    secret = os.environ.get("UPDATE_SIGNING_KEY")
    if not secret:
        with open(KEY_FILE) as f:
            secret = f.read()
    key = Ed25519PrivateKey.from_private_bytes(base64.b64decode(secret.strip()))
    with open(path, "rb") as f:
        signature = key.sign(f.read())
    with open(path + ".sig", "w") as f:
        f.write(base64.b64encode(signature).decode())
    print("signed", path)


if __name__ == "__main__":
    if len(sys.argv) == 2 and sys.argv[1] == "keygen":
        keygen()
    elif len(sys.argv) == 3 and sys.argv[1] == "sign":
        sign(sys.argv[2])
    else:
        sys.exit(__doc__)