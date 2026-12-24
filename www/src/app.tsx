import { Hero } from './components/hero';
import { Loan } from './components/loan';
import { Marks } from './components/marks';
import { Mistakes } from './components/mistakes';
import { Status } from './components/status';
import { Taste } from './components/taste';

export function App() {
  return (
    <>
      <Hero />
      <main className='mx-auto max-w-[1080px] space-y-20 px-5 pt-24 pb-28 md:space-y-28'>
        <Loan />
        <Marks />
        <Mistakes />
        <Taste />
        <Status />
      </main>
    </>
  );
}
