"""Runtime evidence logging and narrow, non-mutating retry authorization."""
import copy
import hashlib
import json
import pathlib
import tempfile
import unittest
from test_v011 import H,T
from test_qwen4exp import fixture, VERSION, CTX, synthetic_log
from hardware import G
from gguf import memory_estimate
from catalog import space, baseline, norm, key, register
from adapter import (build_command, runtime_evidence_logging, verify_evidence_verbosity,
                     qwen4exp_allocation_evidence)
from catalog import estimate_candidate
from autotune import reviewed_unsafe_keys
from unittest.mock import patch

FLAGS='-lv, --verbosity, --log-verbosity N'
REV='aace1f59402c58ada651eb08b736b2edaac597d0'
LOG_PREFIX='0.00.022.363 I cmn  common_param: common_params_print_info: verbosity = '
RUN='20260101-120000-abcdef12'

class RuntimeEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.model=fixture()
        self.est=memory_estimate(self.model,CTX,'q8_0',VERSION,H)
        self.s=space(H,T,self.model,self.est,100*G,None,CTX)
        self.c=norm(baseline(self.s,T),T)

    def test_numeric_logging_aliases_and_fixed_scope(self):
        for alias in ('-lv','--verbosity','--log-verbosity'):
            h=H.replace(FLAGS,alias+' N')
            command=build_command('/fake/server',h,self.model,self.c,CTX,None,1234,'key',VERSION)
            self.assertEqual(command[command.index(alias)+1],'4')
            self.assertEqual(sum(f in command for f in ('-lv','--verbosity','--log-verbosity')),1)
            self.assertEqual(command[command.index('--ctx-size')+1],'524288')
            self.assertEqual(command[command.index('--cache-type-k')+1],'q8_0')
            self.assertEqual(next(x for x in register(h) if x['name']==alias)['status'],'fixed_runtime_control')
        self.assertNotIn('verbosity',self.s)
        self.assertIsNone(runtime_evidence_logging(H,{'arch':'other'},'unreviewed'))
        self.assertEqual(runtime_evidence_logging(H,{'arch':'other'},VERSION)['level'],4)
        with self.assertRaises(RuntimeError): build_command('/fake/server',H.replace(FLAGS,''),self.model,self.c,CTX,None,1234,'key',VERSION)
        with self.assertRaises(RuntimeError): runtime_evidence_logging(H.replace(FLAGS,'--verbosity [0|1|2|3]'),self.model,VERSION)

    def test_effective_verbosity_and_allocation_gates(self):
        allocation,why=estimate_candidate(self.c,self.model,self.est,CTX,100*G,None)
        self.assertIsNone(why)
        setting=runtime_evidence_logging(H,self.model,VERSION)
        with tempfile.TemporaryDirectory() as d:
            p=pathlib.Path(d)/'server.log'
            for log in ('',LOG_PREFIX+'3 (adjust with the \x60-lv N\x60 CLI arg)\n',
                        LOG_PREFIX+'4\n'+LOG_PREFIX+'3\n'):
                p.write_text(log)
                with self.assertRaises(RuntimeError): verify_evidence_verbosity(p,setting)
            # Source-derived synthetic level-4 allocation lines, not a physical log.
            p.write_text(LOG_PREFIX+'4\n')
            self.assertTrue(verify_evidence_verbosity(p,setting)['verified'])
            with self.assertRaises(RuntimeError): qwen4exp_allocation_evidence(p,self.c,self.est,allocation)
            p.write_text(LOG_PREFIX+'4\n'+synthetic_log(self.est,allocation))
            self.assertTrue(verify_evidence_verbosity(p,setting)['verified'])
            self.assertTrue(qwen4exp_allocation_evidence(p,self.c,self.est,allocation)['verified'])

    def test_retry_review_requires_original_identity_and_clean_abort(self):
        with tempfile.TemporaryDirectory() as d:
            root=pathlib.Path(d); folder=root/RUN/'experiments'/'00001'; folder.mkdir(parents=True)
            model={'sha256':'model-sha'}
            old_manifest={'version':'0.1.4','protocol':'native-sse-cold512-gen64-v5-admission-q8_0',
                          'signature':'old','context':CTX,'kv_cache':'q8_0','model':model,
                          'server_sha256':'binary-sha','server_version':VERSION}
            (root/RUN/'manifest.json').write_text(json.dumps(old_manifest))
            guard={'state':'stopped','reason':'Stopverzoek','unit':'fixture.service','cleanup_confirmed':True,
                   'supervisor_valid':True,'watchdog_returncode':0}
            argv=['/fake/server','--model','/fake/model']
            (folder/'guard-status.json').write_text(json.dumps(guard))
            (folder/'guard-config.json').write_text(json.dumps({'command':argv}))
            original=LOG_PREFIX+'3 (adjust with the \x60-lv N\x60 CLI arg)\n0.03.647.301 I srv  server_run_i: model loaded\n'
            (folder/'server.log').write_text(original)
            row={'run_id':RUN,'id':1,'signature':'old','status':'unsafe','phase':'reference',
                 'key':key(self.c),'config':self.c,'data':{'config':self.c,'guard':guard,'command':argv,
                 'evidence':{'context_verified':True},
                 'reason':'Qwen4Exp initialization allocation evidence failed: Qwen4Exp regular/indexer cache allocation logs missing or ambiguous'}}
            manifest=dict(old_manifest,runtime_evidence_logging={'level':4},version='0.1.5',signature='new')
            def review(rows,request=None,m=None):
                return reviewed_unsafe_keys(rows,'new',self.s,self.c,T,root,manifest if m is None else m,request)
            self.assertIn(key(self.c),review([row]))
            with patch('autotune.hypothesis',return_value=None):
                self.assertIn(key(self.c),review([row]))
            before=copy.deepcopy(row)
            self.assertNotIn(key(self.c),review([row],RUN+':1'))
            self.assertEqual(row,before)
            self.assertEqual(manifest['instrumentation_retry_review']['original_log_sha256'],hashlib.sha256(original.encode()).hexdigest())
            from catalog import CPU_NEUTRAL_GPU_FIELDS
            reduced={k:v for k,v in self.c.items() if k not in CPU_NEUTRAL_GPU_FIELDS}
            if reduced!=self.c:
                equivalent=copy.deepcopy(row)
                equivalent.update(config=reduced,key=key(reduced))
                equivalent['data']['config']=reduced
                self.assertIn(key(self.c),review([equivalent]))
                self.assertNotIn(key(self.c),review([equivalent],RUN+':1'))
                self.assertEqual(equivalent['config'],reduced)
                self.assertIn(key(self.c),review([equivalent,dict(row,id=2)],RUN+':1'))
            other=dict(copy.deepcopy(row),id=2)
            self.assertIn(key(self.c),review([row,other],RUN+':1'))
            for field,value in (('server_sha256','changed'),('context',CTX+256),('kv_cache','f16')):
                with self.assertRaises(RuntimeError): review([row],RUN+':1',dict(manifest,**{field:value}))
            for changes in ({'metrics':{}},{'guard':dict(guard,cleanup_confirmed=False)},{'reason':'OOM'}):
                bad=copy.deepcopy(row); bad['data'].update(changes)
                with self.assertRaises(RuntimeError): review([bad],RUN+':1')
            (folder/'server.log').write_text(original+'out of memory\n')
            with self.assertRaises(RuntimeError): review([row],RUN+':1')
            self.assertEqual(row,before)
