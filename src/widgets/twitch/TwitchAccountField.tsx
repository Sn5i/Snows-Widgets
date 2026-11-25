import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import type { TwitchAccount, TwitchDeviceCode } from "../../lib/types";

/**
 * "Connect Twitch" control. Signing in switches every Twitch widget to the official API
 * (faster, more reliable updates). Without it the widgets use the public decapi.me service.
 */
export default function TwitchAccountField() {
  const [account, setAccount] = useState<TwitchAccount | null>(null);
  const [code, setCode] = useState<TwitchDeviceCode | null>(null);
  const [message, setMessage] = useState("");

  useEffect(() => {
    void api
      .twitchAccount()
      .then(setAccount)
      .catch(() => {});
    return () => void api.twitchSignInCancel().catch(() => {});
  }, []);

  if (!account?.available) return null;

  const connect = async () => {
    setMessage("");
    try {
      const device = await api.twitchSignIn();
      setCode(device);
      setAccount(await api.twitchSignInWait());
      setMessage("Connected. Twitch widgets now use the official Twitch API.");
    } catch (e) {
      setMessage(String(e));
    } finally {
      setCode(null);
    }
  };
  const cancel = () => {
    void api.twitchSignInCancel();
    setCode(null);
  };
  const disconnect = async () => {
    await api.twitchSignOut().catch(() => {});
    setAccount(await api.twitchAccount());
    setMessage("Disconnected. Using decapi.me again.");
  };

  return (
    <div className="space-y-2">
      <div className="text-sm font-medium">Twitch account</div>
      {code ? (
        <div className="space-y-2 rounded-lg bg-snow-ink/5 p-3 text-xs">
          <div>
            Your browser opened <b>{code.verificationUri.replace(/^https:\/\//, "")}</b>. Check that it shows
            this code, then press Authorize:
          </div>
          <div className="snow-display select-all text-xl tracking-[0.2em]">{code.userCode}</div>
          <button className="snow-button" onClick={cancel}>
            Cancel
          </button>
        </div>
      ) : account.connected ? (
        <div className="flex items-center justify-between gap-2 text-xs">
          <span>
            Connected as <b>{account.login}</b>
          </span>
          <button className="snow-button" onClick={() => void disconnect()}>
            Disconnect
          </button>
        </div>
      ) : (
        <div className="flex items-center justify-between gap-2 text-xs">
          <span className="opacity-75">Not connected: using the public decapi.me service.</span>
          <button className="snow-action" onClick={() => void connect()}>
            Connect Twitch
          </button>
        </div>
      )}
      {message && (
        <p role="status" className="text-xs opacity-75">
          {message}
        </p>
      )}
    </div>
  );
}
