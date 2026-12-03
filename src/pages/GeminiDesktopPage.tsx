import { GeminiAccountsOverviewView } from './gemini/GeminiAccountsOverviewView';
import { useGeminiAccountsController } from './gemini/useGeminiAccountsController';
import './GeminiDesktopPage.css';

export default function GeminiDesktopPage() {
  const controller = useGeminiAccountsController();
  return <GeminiAccountsOverviewView controller={controller} />;
}
