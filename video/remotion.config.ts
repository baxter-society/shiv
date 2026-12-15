import {execSync} from 'node:child_process';
import {Config} from '@remotion/cli/config';

const detectBrowser = (): string | undefined => {
  if (process.env.REMOTION_CHROME_EXECUTABLE) {
    return process.env.REMOTION_CHROME_EXECUTABLE;
  }
  for (const bin of ['google-chrome', 'chromium', 'chromium-browser']) {
    try {
      const resolved = execSync(`command -v ${bin}`, {stdio: ['ignore', 'pipe', 'ignore']})
        .toString()
        .trim();
      if (resolved) {
        return resolved;
      }
    } catch {
      // Try next browser binary name.
    }
  }
  return undefined;
};

Config.setVideoImageFormat('png');
Config.setOverwriteOutput(true);
Config.setConcurrency(4);

const browser = detectBrowser();
if (browser) {
  Config.setBrowserExecutable(browser);
}
