//! Substrate XCM Toolkit
//!
//! XCM (Cross-Consensus Messaging) utilities and helpers

use std::collections::HashMap;
use std::sync::RwLock;

pub type ParaId = u32;
pub type Balance = u128;
pub type AccountId = u64;

/// XCM Location representation
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MultiLocation {
    Here,
    Parent,
    Parachain(ParaId),
    Account(AccountId),
    Composite(Vec<MultiLocation>),
}

/// Asset identifier
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MultiAsset {
    pub location: MultiLocation,
    pub amount: Balance,
}

/// XCM Instructions
#[derive(Debug, Clone)]
pub enum Instruction {
    WithdrawAsset(MultiAsset),
    DepositAsset { assets: MultiAsset, beneficiary: MultiLocation },
    TransferAsset { assets: MultiAsset, beneficiary: MultiLocation },
    ReserveAssetDeposited(MultiAsset),
    ReceiveTeleportedAsset(MultiAsset),
    Trap(u64),
    ClearOrigin,
    DescendOrigin(MultiLocation),
    ReportError { dest: MultiLocation, query_id: u64 },
}

/// XCM Message
#[derive(Debug, Clone)]
pub struct Xcm {
    pub instructions: Vec<Instruction>,
}

impl Xcm {
    pub fn new() -> Self {
        Self { instructions: Vec::new() }
    }

    pub fn withdraw(mut self, asset: MultiAsset) -> Self {
        self.instructions.push(Instruction::WithdrawAsset(asset));
        self
    }

    pub fn deposit(mut self, assets: MultiAsset, beneficiary: MultiLocation) -> Self {
        self.instructions.push(Instruction::DepositAsset { assets, beneficiary });
        self
    }

    pub fn transfer(mut self, assets: MultiAsset, beneficiary: MultiLocation) -> Self {
        self.instructions.push(Instruction::TransferAsset { assets, beneficiary });
        self
    }
}

impl Default for Xcm {
    fn default() -> Self {
        Self::new()
    }
}

/// XCM Executor
pub struct XcmExecutor {
    balances: RwLock<HashMap<(MultiLocation, MultiLocation), Balance>>,
    holding: RwLock<Vec<MultiAsset>>,
    origin: RwLock<Option<MultiLocation>>,
}

impl XcmExecutor {
    pub fn new() -> Self {
        Self {
            balances: RwLock::new(HashMap::new()),
            holding: RwLock::new(Vec::new()),
            origin: RwLock::new(None),
        }
    }

    pub fn set_balance(&self, owner: MultiLocation, asset: MultiLocation, amount: Balance) {
        self.balances.write().unwrap().insert((owner, asset), amount);
    }

    pub fn get_balance(&self, owner: &MultiLocation, asset: &MultiLocation) -> Balance {
        self.balances.read().unwrap().get(&(owner.clone(), asset.clone())).copied().unwrap_or(0)
    }

    pub fn execute(&self, origin: MultiLocation, xcm: Xcm) -> Result<(), &'static str> {
        *self.origin.write().unwrap() = Some(origin.clone());
        
        for instruction in xcm.instructions {
            match instruction {
                Instruction::WithdrawAsset(asset) => {
                    let key = (origin.clone(), asset.location.clone());
                    let mut balances = self.balances.write().unwrap();
                    let balance = balances.get(&key).copied().unwrap_or(0);
                    
                    if balance < asset.amount {
                        return Err("Insufficient balance");
                    }
                    
                    balances.insert(key, balance - asset.amount);
                    self.holding.write().unwrap().push(asset);
                }
                Instruction::DepositAsset { assets, beneficiary } => {
                    let key = (beneficiary, assets.location.clone());
                    let mut balances = self.balances.write().unwrap();
                    let balance = balances.get(&key).copied().unwrap_or(0);
                    balances.insert(key, balance + assets.amount);
                    
                    self.holding.write().unwrap().retain(|a| a.location != assets.location);
                }
                Instruction::TransferAsset { assets, beneficiary } => {
                    let from_key = (origin.clone(), assets.location.clone());
                    let to_key = (beneficiary, assets.location.clone());
                    
                    let mut balances = self.balances.write().unwrap();
                    let from_balance = balances.get(&from_key).copied().unwrap_or(0);
                    
                    if from_balance < assets.amount {
                        return Err("Insufficient balance");
                    }
                    
                    balances.insert(from_key, from_balance - assets.amount);
                    let to_balance = balances.get(&to_key).copied().unwrap_or(0);
                    balances.insert(to_key, to_balance + assets.amount);
                }
                Instruction::ClearOrigin => {
                    *self.origin.write().unwrap() = None;
                }
                Instruction::Trap(code) => {
                    return Err("Trapped");
                }
                _ => {}
            }
        }
        
        Ok(())
    }
}

impl Default for XcmExecutor {
    fn default() -> Self {
        Self::new()
    }
}

/// XCM Builder helper
pub struct XcmBuilder;

impl XcmBuilder {
    pub fn transfer_to_parachain(para: ParaId, account: AccountId, amount: Balance) -> Xcm {
        Xcm::new()
            .withdraw(MultiAsset {
                location: MultiLocation::Here,
                amount,
            })
            .deposit(
                MultiAsset { location: MultiLocation::Here, amount },
                MultiLocation::Composite(vec![
                    MultiLocation::Parachain(para),
                    MultiLocation::Account(account),
                ]),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_xcm_builder() {
        let xcm = Xcm::new()
            .withdraw(MultiAsset { location: MultiLocation::Here, amount: 100 })
            .deposit(
                MultiAsset { location: MultiLocation::Here, amount: 100 },
                MultiLocation::Account(1),
            );
        
        assert_eq!(xcm.instructions.len(), 2);
    }

    #[test]
    fn test_transfer() {
        let executor = XcmExecutor::new();
        let origin = MultiLocation::Account(1);
        let dest = MultiLocation::Account(2);
        
        executor.set_balance(origin.clone(), MultiLocation::Here, 1000);
        
        let xcm = Xcm::new().transfer(
            MultiAsset { location: MultiLocation::Here, amount: 300 },
            dest.clone(),
        );
        
        executor.execute(origin.clone(), xcm).unwrap();
        
        assert_eq!(executor.get_balance(&origin, &MultiLocation::Here), 700);
        assert_eq!(executor.get_balance(&dest, &MultiLocation::Here), 300);
    }

    #[test]
    fn test_withdraw_deposit() {
        let executor = XcmExecutor::new();
        let origin = MultiLocation::Account(1);
        
        executor.set_balance(origin.clone(), MultiLocation::Here, 500);
        
        let xcm = Xcm::new()
            .withdraw(MultiAsset { location: MultiLocation::Here, amount: 200 })
            .deposit(
                MultiAsset { location: MultiLocation::Here, amount: 200 },
                MultiLocation::Account(2),
            );
        
        executor.execute(origin.clone(), xcm).unwrap();
        
        assert_eq!(executor.get_balance(&origin, &MultiLocation::Here), 300);
        assert_eq!(executor.get_balance(&MultiLocation::Account(2), &MultiLocation::Here), 200);
    }

    #[test]
    fn test_insufficient_balance() {
        let executor = XcmExecutor::new();
        let origin = MultiLocation::Account(1);
        
        executor.set_balance(origin.clone(), MultiLocation::Here, 100);
        
        let xcm = Xcm::new().transfer(
            MultiAsset { location: MultiLocation::Here, amount: 500 },
            MultiLocation::Account(2),
        );
        
        let result = executor.execute(origin, xcm);
        assert!(result.is_err());
    }

    #[test]
    fn test_builder_helper() {
        let xcm = XcmBuilder::transfer_to_parachain(2000, 1, 500);
        assert_eq!(xcm.instructions.len(), 2);
    }
}
