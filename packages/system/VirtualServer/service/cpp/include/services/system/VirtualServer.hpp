#pragma once

#include <psibase/Memo.hpp>
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/crypto.hpp>
#include <services/system/BillingInterface.hpp>
#include <services/user/Tokens.hpp>
#include <services/user/tokenTypes.hpp>
#include <string>
#include <string_view>
#include <vector>

namespace SystemService
{
   struct ServerSpecs
   {
      uint64_t net_bps;
      uint64_t storage_bytes;
      PSIO_REFLECT(ServerSpecs, net_bps, storage_bytes);
   };

   struct NetworkVariables
   {
      uint8_t  block_replay_factor;
      uint64_t per_block_sys_cpu_ns;
      uint64_t obj_storage_bytes;
      uint64_t subj_storage_bytes;
      PSIO_REFLECT(NetworkVariables,
                   block_replay_factor,
                   per_block_sys_cpu_ns,
                   obj_storage_bytes,
                   subj_storage_bytes);
   };

   struct BufferConfig
   {
      uint8_t  threshold_percent;
      uint64_t capacity;
      PSIO_REFLECT(BufferConfig, threshold_percent, capacity);
   };

   /// Virtual Server Service
   ///
   /// This service defines a "virtual server" that represents the subset of a real server that
   /// a node operator dedicates to running their network node. A user then interacts with one
   /// or more virtual servers that are peered together to form a network. The network has
   /// effective specifications that are derived from (and necessarily lower than) the virtual
   /// server specs. The difference in specs comes from various overhead costs incurred by the
   /// management of the network.
   ///
   /// Example diagram:
   ///
   /// .------------------------.  .------------------------.  .------------------------.
   /// |     Actual Server 1    |  |     Actual Server 2    |  |     Actual Server 3    |
   /// |                        |  |                        |  |                        |
   /// |    100 Gbps network    |  |    50 Gbps network     |  |    100 Gbps network    |
   /// |       2 TB disk        |  |       1 TB disk        |  |      300 GB disk       |
   /// |                        |  |                        |  |                        |
   /// | .--------------------. |  | .--------------------. |  | .--------------------. |
   /// | |  Virtual Server 1  | |  | |  Virtual Server 2  | |  | |  Virtual Server 3  | |
   /// | |  10 Gbps network   | |  | |  10 Gbps network   | |  | |  10 Gbps network   | |
   /// | |    100 GB disk     | |  | |    100 GB disk     | |  | |    100 GB disk     | |
   /// | '---------+----------' |  | '---------+----------' |  | '---------+----------' |
   /// '-----------|------------'  '-----------|------------'  '-----------|------------'
   ///             |                           |                           |
   ///             |                           V                           |
   ///             |        .--------------------------------------.       |
   ///             |        |               Network                |       |
   ///             +------->|  .--------------------------------.  |<------+
   ///                      |  |            1 Gbps              |  |
   ///                      |  |    50 GB replicated storage    |  |
   ///                      |  |    50 GB node-local storage    |  |
   ///                      |  '-------------------------------'   |
   ///                      '-------------------^------------------'
   ///                                          |
   ///                                          v
   ///                                    .-----------.
   ///                                    |   User    |
   ///                                    '-----------'
   ///
   /// This service also manages monitoring all of the network's resource consumption, and exposes
   /// an interface that can be used to tune a billing system for rate-limiting per-account resource
   /// consumption. Users can send billing tokens into a "reserve" that can be subsequently redeemed for
   /// resource consumption.
   ///
   /// As physical resources (CPU, disk space, network bandwidth, etc.) are consumed, the
   /// real-time price of the resource is billed to the user's reserved balance. Reserved system
   /// tokens do not equate to any specific resource amounts, since it's dependent upon the spot
   /// price of the consumed resource at the time of consumption.
   ///
   /// Note that this service is unopinionated about how the user gets the billing tokens with
   /// which to pay for the resources. This allows for networks wherein users' billing token
   /// balances are distributed manually by a custodian, as well as networks wherein the
   /// token is distributed by other means (e.g. proof of work, proof of stake, etc.).
   ///
   /// To use:
   /// 1 - The account `transact` names this service as the one that bills
   ///     (`transact::setBillingService`). Transact then makes the first call,
   ///     `startBilling`: it counts what the chain stores and derives the network specs
   ///     using the default server specs.
   /// 2 - Call `init_billing`: Initializes the billing system, naming the token (of the
   ///     `tokens` service) that resources are billed in. The specified `fee_receiver`
   ///     will receive all of the fees paid in it for resources by users.
   /// 3 - Call `enable_billing`: When ready, calling this action enables the
   ///     billing system. The caller must have already filled their resource buffer because
   ///     this action is itself billed.
   ///
   /// > Note: typically, step 1 should be called at system boot, and therefore the network should
   /// >       always at least have some server specs and derived network specs.
   ///
   /// After each of the above steps, the billing service will be enabled, and users will be
   /// required to buy resources to transact with the network. Use the other actions in this
   /// service to manage server specs, network variables, and billing parameters, as needed.
   ///
   /// ## Disk: reservations, the surge fee and the index (gofractally/psibase#2445)
   ///
   /// Disk is bought from a constant-product curve whose state is two figures:
   /// the collateral it holds (what was paid in less what was paid out) and the
   /// bytes left. An account holds RESERVED disk: bytes it paid for and does not
   /// use, with a cost basis. `buy_disk` reserves; a root action that stores more
   /// than it removes uses disk, from the payer's reservation first and then from
   /// the curve; one that removes more than it stores frees disk into the payer's
   /// reservation, at the payer's own average cost, for no tokens; `sell_disk` gives
   /// reserved bytes back for the lesser of their cost basis less a tenth and
   /// what the curve releases. A byte nobody paid for moves the bytes left alone.
   /// A surge fee, a network part and an account part, is paid on bytes taken
   /// from the curve; it is in no cost basis and is never returned.
   struct VirtualServer : public psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber("vserver");

      /// The settings that need no exact point: the first prices of
      /// bandwidth and CPU, and the index of the billing events. Anybody
      /// may send it, at any time; it is done once. It makes no call of
      /// `transact` and does not start the service: `startBilling` does,
      /// which makes these settings too where they are not made.
      void init();

      /// THE START ACTION of the billing interface: the first call
      /// `transact` makes of a service it is told bills, from inside
      /// `transact::setBillingService`, with the block it is started in.
      /// Every billing service answers it, with the calls of a
      /// transaction below; the whole list and the rule of the start
      /// action are in one place, `BillingInterface.hpp` (in Rust,
      /// `psibase::services::billing`).
      ///
      /// This service counts here what the chain stores, and derives the
      /// network's specs and the disk curve from the count. It refuses any
      /// sender but `transact`, refuses where `transact` does not name it
      /// as the service that bills, and refuses a second start.
      void startBilling(BillingInit facts);

      /// Initializes the billing system
      ///
      /// Resources are billed in `token`, a token of the `tokens` service: there is
      /// no token of the network's, so the one this service takes is named here.
      /// The fees are collected for `fee_receiver` in an escrow this service holds
      /// for it (`feesAddress`), from which it withdraws to its own balance when it
      /// likes; nothing is asked of it.
      ///
      /// After calling this action, the billing system is NOT yet enabled. The
      /// `enable_billing` action must be called explicitly to enable user billing.
      void init_billing(psibase::AccountNumber fee_receiver, std::uint32_t token);

      /// Get the account that receives all resource billing fees
      std::optional<psibase::AccountNumber> get_fee_receiver();

      /// The `tokens` token resources are billed in; nothing before `init_billing`.
      ///
      /// Buying fuel, for oneself or for anyone else, is a `tokens` transfer of
      /// this token to `fuelAddress(account)`.
      std::optional<std::uint32_t> get_billing_token();

      /// Pays the fees collected since the last payment into the escrow held for the
      /// account they were collected for (`feesAddress`): one `tokens` transfer per
      /// account owed. Anybody may call it. Settling a transaction only adds to what
      /// is owed.
      void pay_fees();

      /// The fees collected for `receiver` and not yet paid into its escrow.
      UserService::Quantity get_fees_owed(psibase::AccountNumber receiver);

      /// The escrow kind, of this service's own, of an account's fuel: what
      /// it has prepaid for resources. (The token service knows nothing of
      /// fuel: this is a trustee's kind like any other.)
      static constexpr UserService::TokensKind kindFuel = UserService::TokensKind::own(15);
      /// The escrow type of a named reserve of fuel. Unlike an account's main
      /// fuel, a reserve is not kept when it is empty.
      static constexpr UserService::TokensKind kindReserve = UserService::TokensKind::own(16);
      /// The escrow type in which the fees collected for the fee receiver are held.
      static constexpr UserService::TokensKind kindFees = UserService::TokensKind::own(17);
      /// The escrow type in which the spendable half of an inviter's commission
      /// is held where its balance would not take the payment at once. Only
      /// this service pays in; the inviter withdraws, any part, when it likes.
      static constexpr UserService::TokensKind kindCommission = UserService::TokensKind::own(18);

      /// Where an account's fuel is: `vserver.<account>.fuel`, or, with a
      /// `subAccount`, the named reserve `vserver.<account>.<kindReserve>.<tag>`,
      /// whose tag is `reserveTag` of the name.
      static UserService::TokensAddress fuelAddress(psibase::AccountNumber account,
                                                     std::string_view       subAccount = {})
      {
         return fuelAddress(service, account, subAccount);
      }

      /// The same two places WITH WHICHEVER ACCOUNT BILLS: `billing` is the
      /// trustee, where the overload above has the account this service is
      /// deployed on by default. For a caller that names no billing account
      /// of its own: it asks `transact` which service bills
      /// (`Transact::getBillingService`) and pays an account's fuel into
      /// what THAT account holds for it. The kinds and the tag are this
      /// interface's, whatever account answers it.
      static UserService::TokensAddress fuelAddress(psibase::AccountNumber billing,
                                                     psibase::AccountNumber account,
                                                     std::string_view       subAccount)
      {
         if (subAccount.empty())
            return UserService::TokensAddress::held(billing, account, kindFuel);
         return UserService::TokensAddress::tagged(billing, account, kindReserve,
                                                   reserveTag(subAccount));
      }

      /// The tag of the named reserve `subAccount`: the first 8 bytes of the
      /// sha-256 of the name, as a little-endian number; 1 where that is 0
      /// (the token service reads 0 as "no tag"). The Rust twin:
      /// `psibase::services::virtual_server::res_sub_tag`.
      static UserService::TokensTag reserveTag(std::string_view subAccount)
      {
         auto          hash  = psibase::sha256(subAccount.data(), subAccount.size());
         std::uint64_t value = 0;
         for (std::size_t i = 0; i < 8; ++i)
            value |= static_cast<std::uint64_t>(static_cast<std::uint8_t>(hash[i])) << (8 * i);
         return UserService::TokensTag{value == 0 ? 1 : value};
      }

      /// Where the fees collected for `feeReceiver` are held until it withdraws
      /// them to its own balance (a `tokens` transfer of its own, of any part).
      static UserService::TokensAddress feesAddress(psibase::AccountNumber feeReceiver)
      {
         return UserService::TokensAddress::held(service, feeReceiver, kindFees);
      }

      /// Where the spendable half of the commission of `inviter` is held when
      /// its balance would not take it at once.
      static UserService::TokensAddress commissionAddress(psibase::AccountNumber inviter)
      {
         return UserService::TokensAddress::held(service, inviter, kindCommission);
      }

      /// Set the virtual server specs
      ///
      /// These are effectively the minimum specs that any node that participates
      /// in the network must have available.
      void set_specs(ServerSpecs specs);

      /// These variables change how the network specs are derived from the server
      /// specs.
      ///
      /// The "network specs" are the specifications of the server as perceived by
      /// a user of the network, which is not the same as the specs needed by each
      /// of the actual nodes. Only a subset of the nodes resources are available for
      /// use by users of the network to account for other overhead and system
      /// functionality.
      void set_network_variables(NetworkVariables variables);

      /// Enable the billing system
      void enable_billing();

      /// Returns whether the billing system has been enabled
      bool is_billing_enabled();

      /// Empties the sender's named reserve `sub_account` (`fuelAddress(sender,
      /// sub_account)`) into the sender's main credit: what waits in the
      /// reserve's escrow and what is left of the reserve's credit.
      void del_res_sub(std::string sub_account);

      /// Takes what waits in the fuel escrow the running transaction is billed to
      /// into its credit now (a `tokens` transfer into the escrow earlier in the
      /// same transaction), so that the transaction's CPU limit is raised to
      /// what that fuel affords. Never needed for the purchase to count: when a
      /// transaction costs more than its payer's credit, the escrow is taken
      /// before anything is refused (gofractally/psibase#2408).
      void refresh_res();

      /// Register or update the sender as a resource provider.
      ///
      /// The sender must be an active producer with a non-empty candidate endpoint.
      /// `app` must be a valid app subdomain local to this node (begins with `x-`).
      /// `accepted` must be non-empty. Each currency code is free-form, at most 6
      /// characters, and stored lowercase.
      void reg_res_provider(psibase::AccountNumber app, std::vector<std::string> accepted);

      /// Remove the sender's resource provider registration, if any.
      void unreg_res_provider();

      /// Allows the sender to specify one of their sub-accounts as the billable account for
      /// the current transaction.
      ///
      /// This will only succeed if the sender has already been set by `Transact` to be the
      /// billable account.
      void bill_to_sub(std::string sub_account);

      /// Allows the sender to manage the behavior of client-side tooling with respect to the
      /// automatic management of the sender's resource buffer.
      ///
      /// If `config` is None, the account will use a default configuration
      void conf_buffer(std::optional<BufferConfig> config);

      /// Returns the current cost of a typically sized resource buffer
      UserService::Quantity std_buffer_cost();

      /// Set the network bandwidth pricing thresholds
      ///
      /// Configures the idle and congested thresholds used by the pricing algorithm
      /// for network bandwidth billing. These thresholds are ppm values representing
      /// the fraction of total available bandwidth (e.g. 45_0000 = 45%, 55_0000 = 55%).
      ///
      /// Below the idle threshold, the price of network bandwidth will decrease.
      /// Above the congested threshold, the price of network bandwidth will increase.
      ///
      /// # Arguments
      /// * `idle_ppm` - Threshold below which the network is considered idle (ppm)
      /// * `congested_ppm` - Threshold above which the network is considered congested (ppm)
      void net_thresholds(uint32_t idle_ppm, uint32_t congested_ppm);

      /// Set the network bandwidth price change rates
      ///
      /// Configures the rate at which the network bandwidth price increases when
      /// congested and decreases when idle.
      ///
      /// # Arguments
      /// * `doubling_time_sec` - Time it takes to double the price when congested
      /// * `halving_time_sec` - Time it takes to halve the price when idle: at most 3,818 seconds
      void net_rates(uint32_t doubling_time_sec, uint32_t halving_time_sec);

      /// Sets the number of blocks over which to compute the average network usage.
      /// This average usage is compared to the network capacity (every block) to determine
      /// the price of network bandwidth.
      void net_blocks_avg(uint8_t num_blocks);

      /// Sets the size of the billable unit of network bandwidth.
      ///
      /// This unit is also the minimum amount billed for bandwidth in a single transaction.
      void net_min_unit(uint64_t bits);

      /// Returns the current cost (in billing tokens) of consuming the specified amount of network
      /// bandwidth
      UserService::Quantity get_net_cost(uint64_t bytes);

      /// Set the CPU pricing thresholds
      ///
      /// Configures the idle and congested thresholds used by the pricing algorithm
      /// for CPU billing. These thresholds are ppm values representing
      /// the fraction of total available CPU (e.g. 45_0000 = 45%, 55_0000 = 55%).
      ///
      /// Below the idle threshold, the price of CPU will decrease.
      /// Above the congested threshold, the price of CPU will increase.
      ///
      /// # Arguments
      /// * `idle_ppm` - Threshold below which the network is considered idle (ppm)
      /// * `congested_ppm` - Threshold above which the network is considered congested (ppm)
      void cpu_thresholds(uint32_t idle_ppm, uint32_t congested_ppm);

      /// Set the CPU price change rates
      ///
      /// Configures the rate at which the CPU price increases when
      /// congested and decreases when idle.
      ///
      /// # Arguments
      /// * `doubling_time_sec` - Time it takes to double the price when congested
      /// * `halving_time_sec` - Time it takes to halve the price when idle: at most 3,818 seconds
      void cpu_rates(uint32_t doubling_time_sec, uint32_t halving_time_sec);

      /// Sets the number of blocks over which to compute the average CPU usage.
      /// This average usage is compared to the network capacity (every block) to determine
      /// the price of CPU.
      void cpu_blocks_avg(uint8_t num_blocks);

      /// Sets the size of the billable unit of CPU time.
      ///
      /// This unit is also the minimum amount billed for CPU in a single transaction.
      void cpu_min_unit(uint64_t ns);

      /// Sets the processor time one unit of a transaction's stated proof gas
      /// is billed as, in picoseconds (`endTransaction`). 0 bills nothing for
      /// proofs. The service itself sends this.
      void cpu_proof_rate(uint64_t ps_per_unit);

      /// Returns the current cost (in billing tokens) of consuming the specified amount of
      /// CPU time
      UserService::Quantity get_cpu_cost(uint64_t ns);

      /// Reduce the disk-pricing reserve budget by `delta_supply`.
      ///
      /// The reserve budget caps the billing tokens that may be sold into the disk-pricing
      /// relay. Reducing it lowers the spot price of disk.
      void reduce_disk_budget(UserService::Quantity delta_supply);

      /// What taking `bytes` billed bytes of disk from the market costs the
      /// SENDER now, in all: the curve's price, the network surge fee and the
      /// sender's own surge fee (gofractally/psibase#2445). What `buy_disk`
      /// charges, and what a root action that stores `bytes` more than it
      /// removes is charged when its payer has no reserved disk.
      UserService::Quantity get_disk_cost(uint64_t bytes);

      /// What giving back `bytes` of the SENDER's reserved disk (`sell_disk`)
      /// pays now: the lesser of their share of the cost basis less the
      /// give-back fee, and what the curve releases for them.
      UserService::Quantity disk_ref_quote(uint64_t bytes);

      /// The three numbers of the curve a stored row is counted by
      /// (gofractally/psibase#2509): with `n = key + value`, a row is
      /// about `n + min(cap, base + n*n/divisor)`. Fixed in the node's code.
      /// Informative: what a row costs is `psibase::storage_cost`.
      struct StorageCost
      {
         uint32_t base;
         uint32_t divisor;
         uint32_t cap;
         PSIO_REFLECT(StorageCost, base, divisor, cap)
      };
      StorageCost get_storage_cost();

      /// An account's disk: the billed bytes it has paid for and not used
      /// (`reserved`), the net bytes of rows it has itself paid for and that
      /// are still stored (`paid`: a free credits the reservation up to it),
      /// the bytes of the pool of freed bytes accrued to it and not yet
      /// redeemed (`accrued`),
      /// the billing tokens the reservation stands for (`cost_basis`) and those
      /// its bytes paid for stand for (`cost_in_use`), and the account's own
      /// average of bytes taken from the market, decayed to the block
      /// `last_block`.
      struct DiskAccount
      {
         uint64_t reserved;
         uint64_t paid;
         uint64_t accrued;
         uint64_t cost_basis;
         uint64_t cost_in_use;
         uint64_t taken;
         uint32_t last_block;
         PSIO_REFLECT(DiskAccount, reserved, paid, accrued, cost_basis, cost_in_use, taken, last_block)
      };

      /// The disk price index. Prices are the billing token's smallest unit
      /// per MB (1,000,000 bytes). `index` is the spot price averaged over the
      /// trailing window; `cumulative` is the sum, over every block since the
      /// service began, of the spot price at the block's start, modulo 2^64,
      /// to the block `block`.
      struct DiskIndex
      {
         uint64_t index;
         uint64_t spot;
         uint64_t cumulative;
         uint32_t block;
         uint32_t window_blocks;
         PSIO_REFLECT(DiskIndex, index, spot, cumulative, block, window_blocks)
      };

      /// The parameters of disk reservations, the surge fee and the index.
      /// (`surge_blocks_avg` is 1 to 255; `surge_halving_sec` is at most 4,545.)
      struct DiskParams
      {
         uint32_t give_back_fee_ppm    = 100'000;
         uint64_t surge_target_rate    = 32'768;
         uint32_t surge_blocks_avg     = 60;
         uint32_t surge_idle_ppm       = 500'000;
         uint32_t surge_congested_ppm  = 1'000'000;
         uint32_t surge_doubling_sec   = 14'400;
         uint32_t surge_halving_sec    = 3'600;
         uint32_t acct_window_blocks   = 3'600;
         uint64_t acct_allowance       = 1024 * 1024 * 1024;
         uint32_t acct_factor_ppm      = 500'000;
         uint32_t index_window_blocks  = 86'400;
         PSIO_REFLECT(DiskParams,
                      give_back_fee_ppm,
                      surge_target_rate,
                      surge_blocks_avg,
                      surge_idle_ppm,
                      surge_congested_ppm,
                      surge_doubling_sec,
                      surge_halving_sec,
                      acct_window_blocks,
                      acct_allowance,
                      acct_factor_ppm,
                      index_window_blocks)
      };

      /// RESERVE: the sender buys `bytes` of disk from the market and holds
      /// them unused. Its fuel pays the curve's price, which becomes cost
      /// basis, and the surge fee, which is never returned.
      void buy_disk(uint64_t bytes);

      /// GIVE BACK: the sender returns `bytes` of its reserved disk to the
      /// market, and its fuel is credited the lesser of their share of the cost
      /// basis less the give-back fee and what the curve releases.
      void sell_disk(uint64_t bytes);

      /// The disk `user` has reserved. Told to `user` alone.
      DiskAccount get_disk_account(psibase::AccountNumber user);

      /// The disk price index. For any service.
      DiskIndex get_disk_index();

      /// The parameters of disk reservations, the surge fee and the index.
      DiskParams get_disk_params();

      /// Sets them, all at once. The service itself sends this.
      void set_disk_params(DiskParams params);

      /// THE START OF A TRANSACTION (`startTransaction` of the billing
      /// interface), called by `transact` once, before the first action's
      /// authority is checked: who pays, the size of the packed
      /// transaction and the gas it states for the checks of its claims
      /// (both kept for the end), and the block. The service brings its
      /// figures of a block up to the block being built here: nobody
      /// reports a block's start to it.
      ///
      /// THE ANSWER IS THE TRANSACTION'S CPU LIMIT: what the payer's fuel
      /// affords while billing is enabled, and none (`transact`'s default
      /// stays) while it is not.
      TransactionLimits startTransaction(TransactionStart start);

      /// THE SETTLEMENT OF A TRANSACTION (`endTransaction` of the billing
      /// interface), called by `transact` once, at its end
      /// (gofractally/psibase#2437, gofractally/psibase#2445).
      ///
      /// Where the service was started in the transaction, its payer (or
      /// the reserve of it named since) is charged for the transaction's
      /// size, as the start was told it, and for the time: `usage.cpuNs`,
      /// the time the transaction's own run took, and with it the gas the
      /// transaction STATES for the checks of its claims, in the units a
      /// run is counted in, whatever the checks used; 0 for a transaction
      /// with no claim. The gas is billed as processor time at the rate
      /// `cpu_proof_rate` sets, added to `cpuNs`.
      ///
      /// `usage.storedByAction` has one entry per ROOT ACTION of the
      /// transaction, in order: what that action and everything it called
      /// stored, as the node counted it, applied in order. What this
      /// service stored itself inside an action is taken off that action's
      /// figure first. Of the bytes removed, those up to the payer's bytes
      /// paid for are the payer's own; the rest go to the pool of freed
      /// bytes, divided among all accounts in proportion to their bytes
      /// paid for. The bytes added less the payer's own removed are a use
      /// of disk if above zero (from the payer's reservation, then from
      /// the market) or a free into the payer's reservation if below,
      /// which pays no tokens. The payer's credit moves once, for the sum.
      /// The write-only bytes are recorded and not charged.
      /// `usage.systemStored` is what the system's own bookkeeping stored:
      /// taken from the bytes left, charged to nobody. What the settlement
      /// of the transaction before stored itself (a credit row it made) is
      /// in it. A transaction without a payer (the boot's) has all of it
      /// counted as bytes nobody paid for.
      ///
      /// `usage.calledServices` is taken and nothing is done with it.
      void endTransaction(TransactionUsage usage);

      /// The fuel `user` has, and what waits in its fuel escrow to be taken
      /// into it at the next refill: two figures, in the billing token's
      /// smallest unit. Told to `user` alone.
      struct Fuel
      {
         uint64_t fuel;
         uint64_t escrow;
         PSIO_REFLECT(Fuel, fuel, escrow)
      };
      Fuel get_resources(psibase::AccountNumber user);

      /// What a transaction did to its payer's disk, in billed bytes (used
      /// from its reservation, used from the market, reserved, given back,
      /// freed, pooled, redeemed at its start), what the bytes from the
      /// market cost (`curve`, `surge`), the account's disk after it, and
      /// the block and its time: the `disk` of the history event `billed`.
      struct DiskRecord
      {
         uint64_t from_reserve;
         uint64_t from_market;
         uint64_t bought;
         uint64_t sold;
         uint64_t freed;
         uint64_t pooled;
         uint64_t redeemed;
         uint64_t curve;
         uint64_t surge;
         uint64_t reserved;
         uint64_t paid;
         uint64_t cost_basis;
         uint64_t cost_in_use;
         uint32_t block_num;
         uint32_t time_sec;
         PSIO_REFLECT(DiskRecord,
                      from_reserve,
                      from_market,
                      bought,
                      sold,
                      freed,
                      pooled,
                      redeemed,
                      curve,
                      surge,
                      reserved,
                      paid,
                      cost_basis,
                      cost_in_use,
                      block_num,
                      time_sec)
      };

      /// One bar of the network's resources: prices at the bucket's open,
      /// high, low and close, taken once in a block a transaction is billed
      /// in, and how disk was allocated at its close. `interval` is the bucket's length in seconds (7200,
      /// 28800, 86400 or 345600) and `bucket` the second it starts at.
      struct Candle
      {
         uint32_t interval;
         uint32_t bucket;
         uint64_t spot_open;
         uint64_t spot_high;
         uint64_t spot_low;
         uint64_t spot_close;
         uint64_t surge_open;
         uint64_t surge_high;
         uint64_t surge_low;
         uint64_t surge_close;
         uint64_t cpu_open;
         uint64_t cpu_high;
         uint64_t cpu_low;
         uint64_t cpu_close;
         uint64_t net_open;
         uint64_t net_high;
         uint64_t net_low;
         uint64_t net_close;
         uint64_t disk_used;
         uint64_t disk_reserved;
         uint64_t disk_pool;
         uint64_t disk_unpaid;
         uint64_t disk_capacity;
         uint64_t disk_index;
         PSIO_REFLECT(Candle,
                      interval,
                      bucket,
                      spot_open,
                      spot_high,
                      spot_low,
                      spot_close,
                      surge_open,
                      surge_high,
                      surge_low,
                      surge_close,
                      cpu_open,
                      cpu_high,
                      cpu_low,
                      cpu_close,
                      net_open,
                      net_high,
                      net_low,
                      net_close,
                      disk_used,
                      disk_reserved,
                      disk_pool,
                      disk_unpaid,
                      disk_capacity,
                      disk_index)
      };

      /// Whether the block `block` names can hold another transaction
      /// (`canPushTransaction` of the billing interface). Where the stored
      /// figures are of an earlier block than the one asked about, nothing
      /// has been used in that one yet.
      bool canPushTransaction(QueueQuestion block);

      /// The settings of billing events, in the billing token's smallest
      /// unit: what an account pays for each record of its billing in the
      /// history (`history_price`); and what is taken off the bandwidth and
      /// CPU charges of an account that is sent no billing event, in parts
      /// per million (`quiet_discount_ppm`). The service itself sends this.
      void set_billing_params(UserService::Quantity history_price, uint32_t quiet_discount_ppm);

      /// The commission rate: the part of the fees a payer pays that is for
      /// the payer's inviter, in parts per million (100,000 until set). The
      /// service itself sends this.
      void set_commission(uint32_t rate_ppm);

      /// Records the inviter of a new account. From `invite` alone, and only
      /// for an account that has no inviter: it is set once. A tenth (the
      /// commission rate) of the fees `account` pays from then on is
      /// commission, paid each time `account`'s fuel is refilled: a tenth of
      /// it to the inviter's own inviter, if it has one, and the rest to
      /// `inviter`; each share half as fuel and half as billing tokens.
      void set_inviter(psibase::AccountNumber account, psibase::AccountNumber inviter);

      /// The inviter of `account`, if it has one. For anyone.
      std::optional<psibase::AccountNumber> get_inviter(psibase::AccountNumber account);

      /// The sender's choice of billing events: 0, a UI event for each
      /// transaction and nothing kept (the default); `billingHistory`, a
      /// history event as well, which the sender pays for; `billingQuiet`, no
      /// event at all.
      void set_billing_events(uint8_t events);

      static constexpr uint8_t billingHistory = 1;
      static constexpr uint8_t billingQuiet   = 2;

      std::optional<psibase::HttpReply> serveSys(psibase::HttpRequest                  request,
                                                 std::optional<std::int32_t>           socket,
                                                 std::optional<psibase::AccountNumber> user);

      struct Events
      {
         struct History
         {
            // What one transaction cost `account` and did to its disk, kept
            // for an account that asked for it (`set_billing_events`).
            // Negative `cost`: paid more than charged. `disk_moved` is 1
            // when it wrote or removed any billed byte, or reserved, gave
            // back or redeemed, and `disk` says
            // what. Nothing else is emitted for disk in a transaction.
            void billed(psibase::AccountNumber account,
                        uint8_t                reserve,
                        uint64_t               net_bytes,
                        uint64_t               cpu_ns,
                        int64_t                disk_bytes,
                        uint64_t               net_cost,
                        uint64_t               cpu_cost,
                        int64_t                disk_cost,
                        int64_t                cost,
                        uint64_t               credit,
                        uint64_t               disk_added,
                        uint64_t               disk_removed,
                        uint64_t               write_only_bytes,
                        uint8_t                disk_moved,
                        DiskRecord             disk);
            // The state of the network's resources, every 10 blocks. Disk
            // figures are billed bytes; prices are the billing token's
            // smallest unit per MB.
            void block_summary(uint32_t block_num,
                               uint32_t time_sec,
                               uint32_t net_usage_ppm,
                               uint32_t cpu_usage_ppm,
                               uint32_t disk_usage_ppm,
                               uint64_t cpu_price,
                               uint64_t net_price,
                               uint64_t disk_used,
                               uint64_t disk_reserved,
                               uint64_t disk_pool,
                               uint64_t disk_unpaid,
                               uint64_t disk_capacity,
                               uint64_t spot_price,
                               uint64_t surge_fee,
                               uint64_t surge_ppm,
                               uint64_t disk_index);
            // A bar of the network's resources that has closed, of 2
            // hours, 8 hours, a day and 4 days.
            void candle2h(Candle candle);
            void candle8h(Candle candle);
            void candle1d(Candle candle);
            void candle4d(Candle candle);
         };
      };
   };

   PSIO_REFLECT(VirtualServer,
                method(init),
                method(startBilling, facts),
                method(init_billing, fee_receiver, token),
                method(get_fee_receiver),
                method(get_billing_token),
                method(pay_fees),
                method(get_fees_owed, receiver),
                method(set_specs, specs),
                method(set_network_variables, variables),
                method(enable_billing),
                method(is_billing_enabled),
                method(refresh_res),
                method(del_res_sub, attr(sub_account, utf8)),
                method(reg_res_provider, app, attr(accepted, element(utf8))),
                method(unreg_res_provider),
                method(bill_to_sub, attr(sub_account, utf8)),
                method(conf_buffer, config),
                method(std_buffer_cost),
                method(net_thresholds, idle_ppm, congested_ppm),
                method(net_rates, doubling_time_sec, halving_time_sec),
                method(net_blocks_avg, num_blocks),
                method(net_min_unit, bits),
                method(get_net_cost, bytes),
                method(cpu_thresholds, idle_ppm, congested_ppm),
                method(cpu_rates, doubling_time_sec, halving_time_sec),
                method(cpu_blocks_avg, num_blocks),
                method(cpu_min_unit, ns),
                method(cpu_proof_rate, ps_per_unit),
                method(get_cpu_cost, ns),
                method(reduce_disk_budget, delta_supply),
                method(get_disk_cost, bytes),
                method(disk_ref_quote, bytes),
                method(get_storage_cost),
                method(buy_disk, bytes),
                method(sell_disk, bytes),
                method(get_disk_account, user),
                method(get_disk_index),
                method(get_disk_params),
                method(set_disk_params, params),
                method(startTransaction, start),
                method(endTransaction, usage),
                method(get_resources, user),
                method(canPushTransaction, block),
                method(set_billing_params, history_price, quiet_discount_ppm),
                method(set_commission, rate_ppm),
                method(set_inviter, account, inviter),
                method(get_inviter, account),
                method(set_billing_events, events),
                method(serveSys, request, socket, user))

   PSIBASE_REFLECT_HISTORY_EVENTS(
       VirtualServer,
       method(billed,
              account,
              reserve,
              net_bytes,
              cpu_ns,
              disk_bytes,
              net_cost,
              cpu_cost,
              disk_cost,
              cost,
              credit,
              disk_added,
              disk_removed,
              write_only_bytes,
              disk_moved,
              disk),
       method(block_summary,
              block_num,
              time_sec,
              net_usage_ppm,
              cpu_usage_ppm,
              disk_usage_ppm,
              cpu_price,
              net_price,
              disk_used,
              disk_reserved,
              disk_pool,
              disk_unpaid,
              disk_capacity,
              spot_price,
              surge_fee,
              surge_ppm,
              disk_index),
       method(candle2h, candle),
       method(candle8h, candle),
       method(candle1d, candle),
       method(candle4d, candle));

}  // namespace SystemService
