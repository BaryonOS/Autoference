"""Synthetic long-session and bounded-selection regressions; no model is loaded."""
import datetime as dt
import random
import unittest
from types import SimpleNamespace
from unittest.mock import patch

import autotune
import research_session as research
import scheduling as sched
from catalog import Search, bounded_model_view, key, norm


def settings(**kw):
    return SimpleNamespace(**dict(dict(mode='adaptive', minutes=None, deadline=None,
        context=524288, extra_reserve_gib=0), **kw))


class LongBudgetTests(unittest.TestCase):
    def get(self, wall, **kw):
        with patch('autotune.time.monotonic', return_value=100.), \
             patch('autotune.time.time', return_value=wall):
            return autotune.budget(settings(**kw))

    def test_long_presets_and_explicit_multi_day_authorization(self):
        wall=dt.datetime(2026,12,7,23,50,tzinfo=autotune.TZ).timestamp()
        for mode,minutes in [('extended',240),('long',1440),('custom',4320)]:
            supplied=minutes if mode=='custom' else None
            start,end,absolute,cutoff,actual=self.get(wall,mode=mode,minutes=supplied)
            self.assertEqual(end-start,minutes*60)
            self.assertEqual(absolute-wall,minutes*60)
            self.assertEqual(actual,minutes)
            self.assertIsNone(cutoff)
        self.assertEqual(research.parse_duration('2.5d'),3600)
        self.assertEqual(research.parse_duration('4h'),240)

    def test_offset_deadline_crosses_spring_and_autumn_transitions(self):
        for start,deadline,seconds in [
            ('2026-03-29T00:30:00+01:00','2026-03-29T04:30:00+02:00',10800),
            ('2026-10-25T00:30:00+02:00','2026-10-25T04:30:00+01:00',18000),
            ('2026-12-07T23:50:00+01:00','2026-12-09T01:00:00+01:00',90600)]:
            wall=dt.datetime.fromisoformat(start).timestamp()
            begin,end,absolute,_,_=self.get(wall,mode='custom',deadline=deadline)
            self.assertEqual(end-begin,seconds)
            self.assertEqual(absolute-wall,seconds)

    def test_expired_custom_deadline_and_nonfinite_budgets_rejected(self):
        wall=dt.datetime(2026,12,7,23,50,tzinfo=autotune.TZ).timestamp()
        with self.assertRaises(ValueError):
            self.get(wall,mode='custom',deadline='21:45')
        for bad in (0,-1,float('inf'),float('nan'),True):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                self.get(wall,minutes=bad)
        # Both endpoints remain binding even after wall-clock discontinuities.
        self.assertEqual(sched.remaining(1000,2000,55,lambda:900,lambda:1500),45)
        self.assertEqual(sched.remaining(1000,2000,55,lambda:200,lambda:1990),0)


class ResearchContinuationTests(unittest.TestCase):
    def setUp(self):
        self.topo={'affinity':{'all':[0,1,2,3]}}
        self.space={'affinity':['all'],'threads':[1,2,3,4],
                    'threads_batch':[1,2,3,4],'batch':list(range(32,1025,32)),
                    'ubatch':[16,32],'gpu_layers':[0]}
        self.base=norm({k:v[0] for k,v in self.space.items()},self.topo)
        self.search=Search(self.space,self.topo,self.base,random.Random(13),backend='fallback')

    def test_more_than_80_useful_selections_with_real_search(self):
        excluded={'screen':{key(self.base)},'verify':set()}
        progress=research.ResearchProgress()
        for i in range(120):
            self.search.policy=['random']
            c,strategy=self.search.choose([],excluded,lambda c:True,{'gen':10,'prefill':10})
            self.assertIsNotNone(c)
            self.assertNotIn(key(c),excluded['screen'])
            excluded['screen'].add(key(c))
            progress.record_selection(strategy,self.search.last_diagnostics,True)
            progress.record_launch(strategy,{'status':'ok','data':{'physical_execution_started':True}})
            progress.progress(strategy,True)
            self.assertFalse(progress.exhausted())
        self.assertEqual(progress.physical_executions,120)
        self.assertEqual(progress.snapshot()['strategy_counts']['random']['successful'],120)

    def test_admission_failures_bounded_and_distinct_from_execution(self):
        progress=research.ResearchProgress()
        for i in range(20):
            strategy=research.STRATEGIES[i%len(research.STRATEGIES)]
            self.search.policy=[strategy]
            candidate,mode=self.search.choose([],{'screen':set(),'verify':set()},
                lambda c:(False,'synthetic_admission_refusal'),{'gen':10,'prefill':10})
            self.assertIsNone(candidate)
            self.assertLessEqual(self.search.last_diagnostics['counts'].get('proposed',0),400)
            progress.record_selection(mode,self.search.last_diagnostics,False)
            progress.progress(mode,False)
        self.assertTrue(progress.exhausted())
        self.assertEqual(progress.physical_executions,0)
        self.assertEqual(progress.selection_rounds,20)

    def test_model_fitting_view_bounds_repeats_without_mutating_history(self):
        history=[{'key':'same','id':i} for i in range(5000)]
        result=bounded_model_view(history,512,random.Random(1))
        self.assertEqual(len(result),4)
        self.assertEqual([result[0]['id'],result[-1]['id']],[0,4999])
        self.assertEqual(len(history),5000)


if __name__=='__main__':
    unittest.main()
