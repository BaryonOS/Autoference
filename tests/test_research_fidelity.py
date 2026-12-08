"""Software-only checks for protected exploration and occupancy planning."""
import random
import unittest
from unittest.mock import patch
from catalog import Search,norm
from research_session import ResearchProgress
from research_fidelity import plan,valid_request

def request(n,prefill=1000.,gen=100.):
    return dict(total_prompt_tokens=n,prompt_tokens=n,cached_tokens=0,generated_tokens=64,
                stream_token_count=64,token_ids_sha256='c'*64,gen=gen,prefill=prefill,ttft=.1,wall=2.)

class ProtectedTests(unittest.TestCase):
    def test_deficit_retry_does_not_replace_normal_slot(self):
        progress=ResearchProgress()
        for _ in range(5):
            progress.record_selection('exploit',{},True)
            progress.record_launch('exploit',{'status':'ok','data':{'physical_execution_started':True}})
        mode=progress.protected_retry()
        self.assertIn(mode,('random','novelty'))
        progress.record_selection(mode,{'protected_retry':True},False)
        self.assertIsNone(progress.protected_retry())
        self.assertEqual(progress.snapshot()['strategy_counts'][mode]['protected_retries'],1)

    def test_independent_rng_ignores_model_rng_draws(self):
        topo={'affinity':{'all':[0,1,2,3]}}
        space={'affinity':['all'],'threads':[1,2,3,4],'threads_batch':[1,2,3,4],
               'batch':[32,64,128],'ubatch':[16,32],'gpu_layers':[0]}
        base=norm({k:v[0] for k,v in space.items()},topo)
        a=Search(space,topo,base,random.Random(1),seed=22,backend='fallback')
        b=Search(space,topo,base,random.Random(1),seed=22,backend='fallback')
        for _ in range(100): b.rng.random()
        a.policy=['exploit']; b.policy=['exploit']
        excluded={'screen':set(),'verify':set()}
        x=a.choose([],excluded,lambda c:True,{'gen':10,'prefill':10},strategy_override='random')
        y=b.choose([{'metrics':{'gen':999,'prefill':999}}],excluded,lambda c:True,{'gen':10,'prefill':10},strategy_override='random')
        self.assertEqual(x,y); self.assertEqual(a.policy,['exploit'])

    def test_stopping_reason_is_not_global_optimum(self):
        p=ResearchProgress()
        for i in range(20): p.progress(('exploit','interaction','novelty','random','verify')[i%5],False,'budget_rejected')
        self.assertEqual(p.stopping_reason(),'bounded_search_remaining_budget_insufficient')

class FidelityTests(unittest.TestCase):
    @patch('research_fidelity.valid_screen_observation',return_value=True)
    def test_cost_and_coverage(self,_):
        c={'gpu_layers':0}; row={'config':c,'data':{'screen':[request(512)],'long':[]}}
        self.assertEqual(plan(c,[row],524288,100)['selected_tokens'],2048)
        row['data']['long']=[request(2048)]
        self.assertEqual(plan(c,[row],524288,100)['selected_tokens'],8192)
        self.assertIsNone(plan(c,[row],524288,2)['selected_tokens'])
        self.assertIsNone(plan(c,[row],1024,100)['selected_tokens'])
        self.assertIsNone(plan(c,[],524288,100)['selected_tokens'])

    def test_no_inflated_occupancy(self):
        self.assertFalse(valid_request(dict(request(8192),prompt_tokens=2048),8192))
        self.assertFalse(valid_request(dict(request(2048),cached_tokens=1),2048))
