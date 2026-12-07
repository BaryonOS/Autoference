"""Session time policy regressions; no inference or physical resource changes."""
import datetime as dt
import io
import unittest
from types import SimpleNamespace
from unittest.mock import patch

import autotune
import dashboard

def settings(**kw):
    return SimpleNamespace(**dict(dict(mode='adaptive',minutes=None,deadline=None,
        context=524288,extra_reserve_gib=0),**kw))

def wall_at(hour,minute,day=7):
    return dt.datetime(2026,12,day,hour,minute,tzinfo=autotune.TZ).timestamp()

class SessionBudgetTests(unittest.TestCase):
    def get(self,a,wall=None):
        with patch('autotune.time.monotonic',return_value=100.),patch('autotune.time.time',return_value=wall_at(21,56) if wall is None else wall):
            return autotune.budget(a)

    def test_default_adaptive_and_quick_after_old_cutoff(self):
        for mode,minutes in [('adaptive',45),('resume',45),('quick',10)]:
            start,end,wall,cutoff,actual=self.get(settings(mode=mode))
            self.assertEqual(end-start,minutes*60)
            self.assertEqual(wall,wall_at(21,56)+minutes*60)
            self.assertIsNone(cutoff)
            self.assertEqual(actual,minutes)
        start,end,wall,cutoff,actual=self.get(settings(),wall_at(23,50))
        self.assertEqual(end-start,2700)
        self.assertEqual(dt.datetime.fromtimestamp(wall,autotune.TZ).day,8)
        self.assertEqual(autotune.CLEANUP,55)

    def test_explicit_stop_only_shortens_and_never_rolls_over(self):
        for deadline,seconds in [('22:10',840),('23:59',2700),('21:45',0),
                                 ('2026-12-08T00:10:00+01:00',2700)]:
            start,end,wall,cutoff,_=self.get(settings(deadline=deadline))
            self.assertEqual(end-start,seconds)
            self.assertEqual(wall,wall_at(21,56)+seconds)
            self.assertIsNotNone(cutoff)
        start,end,wall,_,_=self.get(settings(deadline='2026-12-08T00:10:00+01:00'),wall_at(23,50))
        self.assertEqual(end-start,1200)
        start,end,wall,_,_=self.get(settings(minutes=5,deadline='23:59'))
        self.assertEqual(end-start,300)

    def test_bad_arguments_and_ambiguous_wall_times(self):
        for kwargs in ({'minutes':float('inf')},{'minutes':0},{'minutes':float('nan')},
                       {'context':524287},{'extra_reserve_gib':-1},
                       {'deadline':'24:00'},{'deadline':'2026-12-07T22:00:00'},
                       {'deadline':'tomorrow'}):
            with self.subTest(kwargs=kwargs),self.assertRaises(ValueError):
                self.get(settings(**kwargs))
        for month,day in ((3,29),(10,25)):
            wall=dt.datetime(2026,month,day,0,0,tzinfo=autotune.TZ).timestamp()
            with self.assertRaises(ValueError): self.get(settings(deadline='02:30'),wall)

    def menu(self,a,replies,wall=None):
        with patch('autotune.time.monotonic',return_value=100.),patch('autotune.time.time',return_value=wall_at(21,56) if wall is None else wall),patch('autotune.note') as note,patch('builtins.input',side_effect=replies):
            result=autotune.guided_session_choice(a)
        return result,'\n'.join(str(c.args[0]) for c in note.call_args_list)

    def test_guided_duration_and_optional_stop(self):
        a=settings(mode='guided')
        result,output=self.menu(a,['3'])
        self.assertEqual(result,('initial',45,None))
        self.assertEqual(self.menu(a,['2'])[0],('quick',10,None))
        self.assertEqual(self.menu(a,['4','20'])[0],('custom',20.,None))
        self.assertEqual(self.menu(a,['4','invalid','4','15'])[0],('custom',15.,None))
        result,output=self.menu(a,['d','22:10','3'])
        self.assertEqual(result,('initial',45,'2026-12-07T22:10:00+01:00'))
        self.assertIn('14.0 min available',output)
        self.assertEqual(self.menu(settings(mode='guided',minutes=8),['2'])[0],('quick',8,None))

    def test_expired_cutoff_hides_all_benchmark_options(self):
        a=settings(mode='guided',deadline='21:45')
        result,output=self.menu(a,['1'])
        self.assertIsNone(result)
        self.assertIn('Insufficient execution time',output)
        for choice in ('2. Quick','3. Initial','4. Custom','5. Extended','6. Long-duration','7. Resume'): self.assertNotIn(choice,output)
        result,_=self.menu(a,['d','','3'])
        self.assertEqual(result,('adaptive',45,None))
        result,output=self.menu(settings(mode='guided',deadline='21:58'),['1'])
        self.assertIsNone(result)
        self.assertIn('Insufficient execution time',output)

    def test_recheck_at_authorization(self):
        a=settings(mode='guided',deadline='22:10')
        # 6 menu eligibility checks, 5 printed budgets, then recheck on choice.
        with patch('autotune.available_session',side_effect=[840]*11+[0]+[0]*6),patch('autotune.note') as note,patch('builtins.input',side_effect=['3','1']):
            self.assertIsNone(autotune.guided_session_choice(a))
        self.assertTrue(any('Insufficient time now' in c.args[0] for c in note.call_args_list))

    def test_cli_and_dashboard_distinguish_expired_from_inspection(self):
        with patch('sys.argv',['autotune.py','adaptive']):
            self.assertIsNone(autotune.parse().deadline)
        self.assertEqual(autotune.timing_args(None,None),[])
        self.assertEqual(autotune.timing_args(20,'22:10'),['--minutes','20','--deadline','22:10'])
        d=dashboard.Dashboard('text',100.,100.,io.StringIO())
        self.assertIn('execution budget exhausted',dashboard.render_lines(d.state,{},100.,1000.)[0])
        d=dashboard.Dashboard('text',100.,None,io.StringIO())
        self.assertIn('inspection; no inference budget',dashboard.render_lines(d.state,{},100.,1000.)[0])

if __name__=='__main__': unittest.main()
