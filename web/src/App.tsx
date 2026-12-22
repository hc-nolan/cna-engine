import { useEffect } from 'react';
import { listPlayers } from './data.ts';
import Games from './pages/Games';
import Leaderboard from './pages/Leaderboard';
import { LiveGame, Replay } from './pages/Live';
import NewTournament from './pages/NewTournament';
import Players from './pages/Players';
import Report from './pages/Report';
import Tournament from './pages/Tournament';
import { go, link, parseRoute, useHash } from './route.ts';
import SetupWizard from './SetupWizard';

export default function App() {
  const hash = useHash();
  const route = parseRoute(hash);

  // With nobody to play yet, a visit to the front page starts at setup.
  useEffect(() => {
    if (parseRoute(window.location.hash).page !== 'games') return;
    listPlayers().then(
      (players) => {
        if (!players.length && parseRoute(window.location.hash).page === 'games') go(link.setup);
      },
      () => undefined, // The games page reports a server that can't be reached.
    );
  }, []);

  // Braces matter: newer browsers return a promise here, which React would call as a cleanup.
  useEffect(() => {
    window.scrollTo(0, 0);
  }, [hash]);

  switch (route.page) {
    case 'live':
      return <LiveGame key={route.id} id={route.id} />;
    case 'replay':
      return <Replay key={route.file} file={route.file} />;
    case 'report':
      return <Report key={route.file} file={route.file} />;
    case 'leaderboard':
      return <Leaderboard />;
    case 'tournaments':
      return <Tournament key={route.id} id={route.id} />;
    case 'new-tournament':
      return <NewTournament />;
    case 'players':
      return <Players />;
    case 'setup':
      return <SetupWizard />;
    default:
      return <Games />;
  }
}
