# Makes a Windows rule that allows everything except the given path, and prints its id. Needs Windows PowerShell 5.
param([string]$path, [string]$out)
$ErrorActionPreference = 'Stop'
$xml = "$out\block.xml"
# A copy of our own: the original can't be opened for writing, which merging asks for.
$all = "$out\allow.xml"
[IO.File]::WriteAllBytes($all, [IO.File]::ReadAllBytes("$env:windir\schemas\CodeIntegrity\ExamplePolicies\AllowAll.xml"))
$rule = New-CIPolicyRule -FilePathRule $path -Deny
$null = Merge-CIPolicy -PolicyPaths $all -Rules $rule -OutputFilePath $xml
$null = Set-CIPolicyIdInfo -FilePath $xml -ResetPolicyID -PolicyName 'Block test'
Set-RuleOption -FilePath $xml -Option 3 -Delete
foreach ($o in 0, 6, 11, 16, 18) { Set-RuleOption -FilePath $xml -Option $o }
$id = ([xml](Get-Content $xml)).SiPolicy.PolicyID
$null = ConvertFrom-CIPolicy -XmlFilePath $xml -BinaryFilePath "$out\$id.cip"
$id
