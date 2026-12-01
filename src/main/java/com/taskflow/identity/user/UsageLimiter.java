package com.taskflow.identity.user;

import com.taskflow.identity.user.exception.UserNotFoundException;
import java.util.EnumMap;
import java.util.List;
import java.util.Map;
import java.util.function.LongSupplier;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;

@Service
@Transactional
public class UsageLimiter {

    private final UserRepository userRepository;
    private final Map<Provider, UsagePolicy> policies = new EnumMap<>(Provider.class);

    public UsageLimiter(UserRepository userRepository, List<UsagePolicy> policies) {
        this.userRepository = userRepository;
        for (UsagePolicy policy : policies) {
            if (this.policies.put(policy.provider(), policy) != null) {
                throw new IllegalStateException("Duplicate usage policy for provider " + policy.provider());
            }
        }
    }

    public Provider beforeCreate(Long userId, UsageResource resource, LongSupplier ownedCount) {
        Provider provider = preCheck(userId);
        User user = lock(userId);
        policyOf(provider).beforeCreate(user, resource, ownedCount);
        return provider;
    }

    public void beforeMutation(Long userId) {
        Provider provider = preCheck(userId);
        User user = lock(userId);
        policyOf(provider).beforeMutation(user);
    }

    private Provider preCheck(Long userId) {
        Provider provider =
                userRepository.findProviderById(userId).orElseThrow(() -> new UserNotFoundException(userId));
        policyOf(provider).beforeLock(userId);
        return provider;
    }

    private User lock(Long userId) {
        return userRepository.findByIdForUpdate(userId).orElseThrow(() -> new UserNotFoundException(userId));
    }

    private UsagePolicy policyOf(Provider provider) {
        UsagePolicy policy = policies.get(provider);
        if (policy == null) {
            throw new IllegalStateException("No usage policy for provider " + provider);
        }
        return policy;
    }
}
